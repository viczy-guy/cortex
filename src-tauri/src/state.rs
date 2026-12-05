//! Application state: the session board, the approval queue and the map of
//! connections waiting for a decision.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use cortex_core::{
    AlwaysRule, Answers, ApprovalQueue, Decision, DecisionResponse, HookEvent, PendingApproval,
    Registered, SessionBoard,
};
use serde::Serialize;
use tokio::sync::{oneshot, Notify};

/// Serializable snapshot sent to the island on every change.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub sessions: Vec<cortex_core::Session>,
    pub approvals: Vec<PendingApproval>,
}

/// What a connection does after registering a blocking event.
pub enum Blocking {
    /// Reply right away (Always rule, or nothing Cortex can show).
    Immediate(DecisionResponse),
    /// A card is up: wait for the user on this receiver.
    Wait(oneshot::Receiver<DecisionResponse>),
}

#[derive(Default)]
struct Domain {
    board: SessionBoard,
    approvals: ApprovalQueue,
}

#[derive(Default)]
pub struct AppState {
    domain: Mutex<Domain>,
    /// Serializes saves so the file always ends up with the newest rules.
    rules_io: Mutex<()>,
    /// Connections parked on a pending request, keyed by request id.
    responders: Mutex<HashMap<String, oneshot::Sender<DecisionResponse>>>,
    /// Wakes the janitor task when there is something to clean later.
    pub janitor: Notify,
    /// The requests asked from the island that are running (ADR 0006): an
    /// event's request mark counts only for one of these.
    requests: Mutex<HashSet<String>>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl AppState {
    pub fn with_rules(rules: Vec<AlwaysRule>) -> Self {
        Self {
            domain: Mutex::new(Domain {
                approvals: ApprovalQueue::with_rules(rules),
                ..Domain::default()
            }),
            ..Self::default()
        }
    }

    pub fn rules(&self) -> Vec<AlwaysRule> {
        self.domain
            .lock()
            .expect("state poisoned")
            .approvals
            .rules()
            .to_vec()
    }

    /// `Ok(changed)`. On `Err` the rule is gone for now but still on disk:
    /// the caller must tell the user it comes back at the next launch.
    pub fn remove_rule(&self, rule: &AlwaysRule) -> Result<bool, String> {
        let changed = self
            .domain
            .lock()
            .expect("state poisoned")
            .approvals
            .remove_rule(rule);
        if changed {
            self.persist_rules()?;
        }
        Ok(changed)
    }

    /// As [`remove_rule`](Self::remove_rule), for every rule.
    pub fn clear_rules(&self) -> Result<bool, String> {
        let changed = self
            .domain
            .lock()
            .expect("state poisoned")
            .approvals
            .clear_rules();
        if changed {
            self.persist_rules()?;
        }
        Ok(changed)
    }

    fn persist_rules(&self) -> Result<(), String> {
        let _io = self.rules_io.lock().expect("rules I/O poisoned");
        crate::rules::save(&self.rules())
    }

    pub fn open_request(&self, id: &str) {
        self.requests
            .lock()
            .expect("requests poisoned")
            .insert(id.to_owned());
    }

    pub fn close_request(&self, id: &str) {
        self.requests.lock().expect("requests poisoned").remove(id);
    }

    /// An event's request mark (ADR 0006) counts only for a request Ferlo
    /// started and that still runs: any other is dropped, and the event is an
    /// ordinary one.
    pub fn check_request(&self, event: &mut HookEvent) {
        let known = event.request.as_ref().is_some_and(|id| {
            self.requests
                .lock()
                .expect("requests poisoned")
                .contains(id)
        });
        if !known {
            event.request = None;
        }
    }

    /// Apply a non-blocking event. Returns `true` when visible state changed.
    pub fn apply_event(&self, event: &HookEvent) -> bool {
        let changed = {
            let mut domain = self.domain.lock().expect("state poisoned");
            let changed = domain.board.apply(event, now_ms());
            let key = cortex_core::SessionKey {
                agent: event.agent.clone(),
                session_id: event.session_id.clone(),
            };
            // A subagent's event: another card of the session still waits.
            let held = domain.approvals.waits_for(&key) && domain.board.hold_waiting(&key);
            changed || held
        };
        self.janitor.notify_one();
        changed
    }

    /// Register a blocking event (approval or question).
    pub fn register_blocking(&self, event: &HookEvent, request_id: String) -> Blocking {
        let mut domain = self.domain.lock().expect("state poisoned");
        let now = now_ms();

        match domain.approvals.register(event, request_id.clone(), now) {
            Registered::AutoAllow => {
                domain.board.apply(event, now);
                let key = cortex_core::SessionKey {
                    agent: event.agent.clone(),
                    session_id: event.session_id.clone(),
                };
                close_wait(&mut domain, &key);
                Blocking::Immediate(DecisionResponse::new(Decision::Allow))
            }
            Registered::Skip => Blocking::Immediate(DecisionResponse::new(Decision::Ask)),
            Registered::Card(_) => {
                domain.board.apply(event, now);
                let (tx, rx) = oneshot::channel();
                drop(domain);
                self.responders
                    .lock()
                    .expect("responders poisoned")
                    .insert(request_id, tx);
                self.janitor.notify_one();
                Blocking::Wait(rx)
            }
        }
    }

    /// Resolve a pending approval from the UI. `always` records a rule.
    /// `None` for unknown/stale ids (nothing is sent anywhere); otherwise
    /// whether all of it holds: an Always with no rule kept (none for this
    /// request, or the list full) or not written down is `Some(false)`, so
    /// the card never says "Rule saved" for it (#256).
    pub fn resolve(&self, request_id: &str, ui_decision: &str) -> Option<bool> {
        let decision = match ui_decision {
            "allow" | "always" => Decision::Allow,
            "deny" => Decision::Deny,
            "ask" => Decision::Ask,
            _ => return None,
        };
        let kept = {
            let mut domain = self.domain.lock().expect("state poisoned");
            let taken = if ui_decision == "always" {
                domain.approvals.take_always(request_id)
            } else {
                domain.approvals.take(request_id)
            };
            let approval = taken?;
            // A question cannot be "allowed" without answers.
            if !approval.questions.is_empty() && decision == Decision::Allow {
                close_wait(&mut domain, &approval.session);
                drop(domain);
                self.send(request_id, DecisionResponse::new(Decision::Ask));
                return Some(ui_decision != "always");
            }
            close_wait(&mut domain, &approval.session);
            approval
                .always_rule
                .is_some_and(|rule| domain.approvals.rules().contains(&rule))
        };
        // Answer the agent first: it must never wait on our disk.
        self.send(request_id, DecisionResponse::new(decision));
        if ui_decision == "always" {
            // No rule kept, nothing to write: allowed once.
            if !kept {
                return Some(false);
            }
            // Not saved means asked again after a restart: the safe direction.
            if let Err(error) = self.persist_rules() {
                eprintln!("cortex: {error}");
                return Some(false);
            }
        }
        Some(true)
    }

    /// Answer a pending question from the UI. Every answer must belong to a
    /// question of that exact card; otherwise nothing happens.
    pub fn answer(&self, request_id: &str, answers: Answers) -> bool {
        {
            let mut domain = self.domain.lock().expect("state poisoned");
            let valid = domain.approvals.pending().iter().any(|p| {
                p.request_id == request_id
                    && !p.questions.is_empty()
                    && answers.len() == p.questions.len()
                    && p.questions.iter().all(|q| {
                        answers
                            .get(&q.question)
                            .is_some_and(|a| is_valid_answer(a, q))
                    })
            });
            if !valid {
                return false;
            }
            let Some(approval) = domain.approvals.take(request_id) else {
                return false;
            };
            close_wait(&mut domain, &approval.session);
        }
        self.send(request_id, DecisionResponse::answered(answers));
        true
    }

    /// The waiting connection died (hook timed out, or the user answered in
    /// the terminal): drop the card. Returns `true` when something was removed.
    pub fn cancel(&self, request_id: &str) -> bool {
        self.responders
            .lock()
            .expect("responders poisoned")
            .remove(request_id);
        let mut domain = self.domain.lock().expect("state poisoned");
        match domain.approvals.take(request_id) {
            Some(approval) => {
                close_wait(&mut domain, &approval.session);
                true
            }
            None => false,
        }
    }

    /// Janitor pass: GC sessions, expire stale approvals (answering `Ask`, or
    /// `Deny` for a request asked from the island, ADR 0006). Returns
    /// `(visible state changed, when the next pass is due, the requests whose
    /// card nobody answered)`; `None` when nothing is left to clean.
    pub fn sweep(&self) -> (bool, Option<u64>, Vec<String>) {
        let (changed, expired, next_due_ms) = {
            let mut domain = self.domain.lock().expect("state poisoned");
            let now = now_ms();
            let gc_changed = domain.board.gc(now);
            let expired = domain.approvals.expire(now);
            for approval in &expired {
                close_wait(&mut domain, &approval.session);
            }
            let next_due_ms = [domain.board.next_gc_ms(), domain.approvals.next_expiry_ms()]
                .into_iter()
                .flatten()
                .min();
            (gc_changed || !expired.is_empty(), expired, next_due_ms)
        };
        let mut unanswered = Vec::new();
        for approval in expired {
            let decision = match &approval.request {
                Some(request) => {
                    unanswered.push(request.clone());
                    Decision::Deny
                }
                None => Decision::Ask,
            };
            self.send(&approval.request_id, DecisionResponse::new(decision));
        }
        (changed, next_due_ms, unanswered)
    }

    /// A card is waiting for the user.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn has_pending(&self) -> bool {
        let domain = self.domain.lock().expect("state poisoned");
        !domain.approvals.pending().is_empty()
    }

    pub fn snapshot(&self) -> Snapshot {
        let domain = self.domain.lock().expect("state poisoned");
        Snapshot {
            sessions: domain.board.snapshot().into_iter().cloned().collect(),
            approvals: domain.approvals.pending().into_iter().cloned().collect(),
        }
    }

    /// Hand the response to the parked connection, if it is still there.
    fn send(&self, request_id: &str, response: DecisionResponse) {
        let sender = self
            .responders
            .lock()
            .expect("responders poisoned")
            .remove(request_id);
        if let Some(tx) = sender {
            // The connection may have died; that is fine.
            let _ = tx.send(response);
        }
    }
}

/// An answer is one of the option labels — or, for multi-select, a
/// comma-separated list of them.
/// A card of the session closed: it stops waiting on the user only with its
/// last one (subagents ask side by side, #245).
fn close_wait(domain: &mut Domain, session: &cortex_core::SessionKey) {
    if !domain.approvals.waits_for(session) {
        domain.board.approval_closed(session);
    }
}

fn is_valid_answer(answer: &str, question: &cortex_core::approval::Question) -> bool {
    let is_label = |s: &str| question.options.iter().any(|o| o.label == s);
    if question.multi_select {
        !answer.is_empty() && answer.split(", ").all(is_label)
    } else {
        is_label(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaded_rules_auto_allow_matching_requests_and_snapshots_are_independent() {
        let rule = AlwaysRule {
            tool_name: "Bash".into(),
            pattern: "cargo".into(),
        };
        let state = AppState::with_rules(vec![rule.clone()]);
        let mut copy = state.rules();
        copy.clear();
        assert_eq!(state.rules(), vec![rule]);
        let event = HookEvent::parse(r#"{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{"command":"cargo test"}}"#).unwrap();
        assert!(
            matches!(state.register_blocking(&event, "r".into()), Blocking::Immediate(response) if response.decision == Decision::Allow)
        );
        assert_eq!(state.resolve("missing", "always"), None);
        // A card waiting holds its answer once; a second one is stale (#256).
        let other = HookEvent::parse(r#"{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{"command":"ls"}}"#).unwrap();
        assert!(matches!(
            state.register_blocking(&other, "w".into()),
            Blocking::Wait(_)
        ));
        assert_eq!(state.resolve("w", "deny"), Some(true));
        assert_eq!(state.resolve("w", "deny"), None);
        // An Always with no rule to keep is answered, but holds no rule (and writes none).
        let compound = HookEvent::parse(r#"{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{"command":"ls; rm -rf x"}}"#).unwrap();
        assert!(matches!(
            state.register_blocking(&compound, "c".into()),
            Blocking::Wait(_)
        ));
        // Never a rule here: one would be written to the real file.
        assert!(state
            .snapshot()
            .approvals
            .iter()
            .all(|a| a.always_rule.is_none()));
        assert_eq!(state.resolve("c", "always"), Some(false));
        let question = HookEvent::parse(r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which?","header":"H","multiSelect":false,"options":[{"label":"A","description":""},{"label":"B","description":""}]}]}}"#).unwrap();
        assert!(matches!(
            state.register_blocking(&question, "q".into()),
            Blocking::Wait(_)
        ));
        assert_eq!(state.resolve("q", "always"), Some(false));
        assert_eq!(state.rules().len(), 1);
    }

    #[test]
    fn only_a_running_request_of_ferlos_marks_an_event() {
        let state = AppState::default();
        let id = "0b5a7c1e-3f2d-4a6b-8c9d-0e1f2a3b4c5d";
        let line = format!(
            r#"{{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{{"command":"ls"}},"cortex_request":"{id}"}}"#
        );
        let mut stranger = HookEvent::parse(&line).unwrap();
        state.check_request(&mut stranger);
        assert_eq!(stranger.request, None);
        state.open_request(id);
        let mut ours = HookEvent::parse(&line).unwrap();
        state.check_request(&mut ours);
        assert_eq!(ours.request.as_deref(), Some(id));
        state.close_request(id);
        let mut late = HookEvent::parse(&line).unwrap();
        state.check_request(&mut late);
        assert_eq!(late.request, None);
    }
}
