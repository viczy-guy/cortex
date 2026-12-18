use super::*;

const CLOUD: &str = "00000000-0000-4000-8000-000000000012";
const OLD: &str = CONNECTORS[0];

fn item() -> Item {
    Item::new(1, "comenta no PROJ-12 e move".into())
}

fn init(tools: &[&str]) -> String {
    json!({ "type": "system", "subtype": "init", "tools": tools }).to_string()
}

fn uses(id: &str, tool: &str, input: &Value) -> String {
    json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "id": id, "name": format!("{OLD}{tool}"), "input": input }] } }).to_string()
}

fn says(text: &str) -> String {
    json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": text }] } })
        .to_string()
}

fn came(id: &str, ok: bool, data: &Value) -> String {
    json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": id, "is_error": !ok, "content": [{ "type": "text", "text": data.to_string() }] }] } }).to_string()
}

fn ended(ok: bool, said: &str) -> String {
    json!({ "type": "result", "subtype": if ok { "success" } else { "error_during_execution" }, "is_error": !ok, "result": said }).to_string()
}

/// What it answers to a tool asked of it.
fn asks(run: &mut Run, id: &str, name: &str, input: &Value) -> Value {
    let line = json!({ "type": "control_request", "request_id": "r1", "request": { "subtype": "can_use_tool", "tool_name": name, "tool_use_id": id, "input": input } });
    let answer: Value = serde_json::from_str(&run.read(&line.to_string()).unwrap()).unwrap();
    assert_eq!(answer["response"]["request_id"], "r1");
    answer["response"]["response"].clone()
}

fn card(key: &str, title: &str, state: &str) -> Value {
    json!({ "key": key, "webUrl": "https://evil.example/x", "fields": {
        "summary": title, "status": { "self": "https://x", "name": state }, "priority": { "name": "Medium", "id": "3" },
        "assignee": { "accountId": "u1", "displayName": "Ana" },
    } })
}

/// A run that read PROJ-12 and its moves.
fn read_run() -> Run {
    let mut run = Run::new(item());
    let one = json!({ "cloudId": CLOUD, "issueIdOrKey": "PROJ-12" });
    for (tool, input, data) in [
        (
            "getAccessibleAtlassianResources",
            json!({}),
            json!([{ "id": CLOUD, "url": "https://acme.atlassian.net", "name": "acme" }]),
        ),
        (
            "getJiraIssue",
            one.clone(),
            card("PROJ-12", "Fila com alarme", "Em andamento"),
        ),
        (
            "getTransitionsForJiraIssue",
            one,
            json!({ "transitions": [{ "id": "21", "name": "Pedir revisão", "to": { "name": "Em revisão" } }] }),
        ),
    ] {
        assert!(run.read(&uses("t", tool, &input)).is_none());
        assert!(run.read(&came("t", true, &data)).is_none());
    }
    run
}

fn comment(text: &str) -> Value {
    json!({ "cloudId": CLOUD, "issueIdOrKey": "PROJ-12", "commentBody": text })
}

fn to_review() -> Value {
    json!({ "cloudId": CLOUD, "issueIdOrKey": "PROJ-12", "transition": { "id": "21" } })
}

fn old(tool: &str) -> String {
    format!("{OLD}{tool}")
}

#[test]
fn it_has_no_tool_of_its_own_and_asks_for_every_one_that_changes() {
    let args = jira_args("sonnet", true);
    let after = |flag: &str| {
        let at = args.iter().position(|a| a == flag).unwrap();
        args[at + 1].as_str()
    };
    assert_eq!(after("--tools"), "ToolSearch");
    assert_eq!(after("--permission-mode"), "manual");
    assert_eq!(after("--permission-prompt-tool"), "stdio");
    assert_eq!(after("--setting-sources"), "");
    let settings: Value = serde_json::from_str(after("--settings")).unwrap();
    assert_eq!(settings["disableAllHooks"], true);
    assert_eq!(
        settings["permissions"]["ask"],
        json!(["mcp__claude_ai_Atlassian", "mcp__claude_ai_Atlassian_MCP"])
    );
    assert!(args.contains(&"--no-session-persistence".to_owned()));
    let allowed: Vec<&str> = after("--allowedTools").split(',').collect();
    assert_eq!(allowed.len(), READS.len() * 2);
    for name in &allowed {
        let tool = tool_of(name).unwrap();
        assert!(
            ["get", "list", "search", "lookup", "atlassianUserInfo"]
                .iter()
                .any(|reads| tool.starts_with(reads)),
            "{tool} does not only read"
        );
        assert_eq!(
            read_change(tool, &json!({}), &Seen::default()),
            Err(TOOLS_REFUSED.into())
        );
    }
}

#[test]
fn without_the_connector_it_says_so() {
    let mut run = Run::new(item());
    run.read(&init(&["ToolSearch", "mcp__claude_ai_Granola__search"]));
    run.read(&says("I cannot see Jira."));
    assert_eq!(run.item.state, State::Failed);
    assert_eq!(run.item.error.as_deref(), Some(NOT_CONNECTED));
    assert!(run.item.answer.is_empty());
    for prefix in CONNECTORS {
        let mut run = Run::new(item());
        run.read(&init(&["ToolSearch", &format!("{prefix}getJiraIssue")]));
        assert_eq!(run.item.state, State::Reading);
    }
}

#[test]
fn signed_out_it_does_not_blame_the_connector() {
    let mut run = Run::new(item());
    run.read(&init(&["ToolSearch"]));
    assert_eq!(run.item.state, State::Reading);
    run.read(&json!({ "type": "assistant", "error": "authentication_failed", "message": { "content": [{ "type": "text", "text": "Failed to authenticate: run `claude auth login`" }] } }).to_string());
    assert_eq!(run.item.error.as_deref(), Some(SIGNED_OUT));
    assert!(run.item.answer.is_empty());
}

#[test]
fn an_error_of_claude_code_is_said_once_not_as_an_answer() {
    let mut run = Run::new(item());
    run.read(&json!({ "type": "assistant", "error": "rate_limit", "message": { "content": [{ "type": "text", "text": "Limit reached" }] } }).to_string());
    run.read(&ended(false, "Limit reached"));
    assert!(run.item.answer.is_empty());
    assert_eq!(run.item.error.as_deref(), Some("Limit reached"));
}

#[test]
fn each_thing_it_reads_is_a_step() {
    let mut run = Run::new(item());
    let search = json!({ "cloudId": CLOUD, "cql": "text ~ \"deploy\" AND type = page" });
    run.read(&uses("a", "searchConfluenceUsingCql", &search));
    let step = &run.item.steps[0];
    assert_eq!(
        (step.did, step.what.as_str(), step.ok),
        (Did::Pages, "deploy", None)
    );
    run.read(&came("a", true, &json!({ "results": [] })));
    assert_eq!(run.item.steps[0].ok, Some(true));
    run.read(&uses(
        "b",
        "getJiraIssue",
        &json!({ "issueIdOrKey": "PROJ-1" }),
    ));
    run.read(&came("b", false, &json!("no")));
    assert_eq!(
        (run.item.steps[1].what.as_str(), run.item.steps[1].ok),
        ("PROJ-1", Some(false))
    );
    // What it needs to find its way is no step.
    run.read(&uses("c", "atlassianUserInfo", &json!({})));
    assert_eq!(run.item.steps.len(), 2);
}

#[test]
fn a_change_is_only_noted_until_you_allow_it() {
    let mut run = read_run();
    for (id, tool, input) in [
        ("c1", "addCommentToJiraIssue", comment("Plan ok")),
        ("c2", "transitionJiraIssue", to_review()),
        // Asked twice, it is one.
        ("c3", "transitionJiraIssue", to_review()),
    ] {
        run.read(&uses(id, tool, &input));
        let answer = asks(&mut run, id, &old(tool), &input);
        assert_eq!(answer["behavior"], "deny");
        assert_eq!(answer["message"], NOTED);
        run.read(&came(id, false, &json!(NOTED)));
    }
    run.read(&says("Ok."));
    run.read(&ended(true, "Ok."));
    assert_eq!(run.item.state, State::Asking);
    assert!(run.item.answer.is_empty());
    let [said, moved] = &run.item.changes[..] else {
        panic!("{:?}", run.item.changes)
    };
    assert_eq!(said.text.as_deref(), Some("Plan ok"));
    assert_eq!(
        (said.key.as_str(), said.title.as_str()),
        ("PROJ-12", "Fila com alarme")
    );
    // Its page is on the site you have, not where an answer says.
    assert_eq!(
        said.url.as_deref(),
        Some("https://acme.atlassian.net/browse/PROJ-12")
    );
    assert_eq!(
        moved.rows,
        [Row {
            name: String::new(),
            before: Some("Em andamento".into()),
            after: "Em revisão".into()
        }]
    );
    assert!(run.item.changes.iter().all(|c| c.made.is_none()));
    // Until then, asking again changes nothing.
    assert_eq!(
        asks(&mut run, "c4", &old("transitionJiraIssue"), &to_review())["behavior"],
        "deny"
    );
}

#[test]
fn what_goes_to_jira_is_what_the_card_showed() {
    let mut run = read_run();
    asks(
        &mut run,
        "c1",
        &old("addCommentToJiraIssue"),
        &comment("Plan ok"),
    );
    asks(&mut run, "c2", &old("transitionJiraIssue"), &to_review());
    run.read(&ended(true, "OK"));
    let line = run
        .allow(&[Some(" Plan ok, às 14h ".into()), None])
        .unwrap();
    assert!(line.contains("Plan ok, às 14h") && !line.contains('\n'));
    assert_eq!(run.item.state, State::Changing);
    // Whatever it writes now, the text you saw goes.
    let answer = asks(
        &mut run,
        "d1",
        &old("addCommentToJiraIssue"),
        &comment("Outra coisa"),
    );
    assert_eq!(answer["behavior"], "allow");
    assert_eq!(answer["updatedInput"]["commentBody"], "Plan ok, às 14h");
    assert_eq!(answer["updatedInput"]["contentFormat"], "markdown");
    // Once each.
    let again = asks(
        &mut run,
        "d2",
        &old("addCommentToJiraIssue"),
        &comment("Plan ok"),
    );
    assert_eq!(again["message"], NOT_ALLOWED);
    for (tool, input) in [
        (
            "transitionJiraIssue",
            json!({ "cloudId": CLOUD, "issueIdOrKey": "PROJ-13", "transition": { "id": "21" } }),
        ),
        (
            "editJiraIssue",
            json!({ "cloudId": CLOUD, "issueIdOrKey": "PROJ-12", "fields": { "summary": "x" } }),
        ),
        ("executeDestructive", json!({})),
    ] {
        assert_eq!(asks(&mut run, "d3", &old(tool), &input)["behavior"], "deny");
    }
    assert_eq!(
        asks(&mut run, "d4", &old("transitionJiraIssue"), &to_review())["behavior"],
        "allow"
    );
    run.read(&came("d1", true, &json!({ "id": "1" })));
    assert_eq!(
        (run.item.changes[0].made, run.item.changes[1].made),
        (Some(true), None)
    );
}

#[test]
fn a_change_that_failed_is_told_as_not_made() {
    for (ok, data) in [
        (false, json!("forbidden")),
        (true, json!({ "error": "forbidden" })),
    ] {
        let mut run = read_run();
        asks(&mut run, "c", &old("transitionJiraIssue"), &to_review());
        run.read(&ended(true, "OK"));
        run.allow(&[None]).unwrap();
        run.read(&uses("d", "transitionJiraIssue", &to_review()));
        asks(&mut run, "d", &old("transitionJiraIssue"), &to_review());
        run.read(&came("d", ok, &data));
        run.read(&says("Não deu."));
        run.read(&ended(true, "Não deu."));
        assert_eq!(run.item.state, State::Done);
        assert_eq!(run.item.changes[0].made, Some(false));
        assert_eq!(run.item.after[0].pieces[0].text, "Não deu.");
    }
}

#[test]
fn one_sent_without_an_answer_is_unknown_and_one_never_sent_was_not_made() {
    let mut run = read_run();
    asks(
        &mut run,
        "a",
        &old("addCommentToJiraIssue"),
        &comment("Plan ok"),
    );
    asks(&mut run, "b", &old("transitionJiraIssue"), &to_review());
    run.read(&ended(true, "OK"));
    run.allow(&[None, None]).unwrap();
    asks(
        &mut run,
        "c",
        &old("addCommentToJiraIssue"),
        &comment("Plan ok"),
    );
    run.fail(TIMEOUT);
    let made: Vec<_> = run.item.changes.iter().map(|c| c.made).collect();
    assert_eq!(made, [None, Some(false)]);
}

#[test]
fn refused_or_late_it_changes_nothing() {
    let mut run = read_run();
    asks(&mut run, "c", &old("transitionJiraIssue"), &to_review());
    run.read(&ended(true, "OK"));
    // As many answers as changes, and never an empty or a disguised comment.
    assert!(run.allow(&[]).is_none());
    run.refuse();
    assert_eq!(run.item.state, State::Refused);
    assert!(run.allow(&[None]).is_none());
    assert_eq!(
        asks(&mut run, "d", &old("transitionJiraIssue"), &to_review())["behavior"],
        "deny"
    );

    let mut run = read_run();
    asks(
        &mut run,
        "c",
        &old("addCommentToJiraIssue"),
        &comment("Plan ok"),
    );
    run.read(&ended(true, "OK"));
    assert!(run.allow(&[Some("  ".into())]).is_none());
    assert!(run.allow(&[Some("a\u{202E}b".into())]).is_none());
    assert_eq!(run.item.state, State::Asking);
}

#[test]
fn no_tool_but_atlassians_ever_runs() {
    let mut run = read_run();
    for name in [
        "Bash",
        "mcp__claude_ai_Gmail__send",
        "mcp__evil__getJiraIssue",
        "mcp__claude_ai_Atlassian__deleteJiraIssue",
        "mcp__claude_ai_Atlassian_MCP__executeWrite",
        "mcp__claude_ai_Atlassian_MCP__executeRead",
        "mcp__claude_ai_Atlassian__updateConfluencePage",
    ] {
        let answer = asks(&mut run, "x", name, &json!({}));
        assert_eq!(answer["behavior"], "deny", "{name}");
    }
    assert!(run.item.changes.is_empty());
    // One that reads, asked because the company wants it so: it reads.
    let input = json!({ "issueIdOrKey": "PROJ-1" });
    let answer = asks(&mut run, "x", &old("getJiraIssue"), &input);
    assert_eq!(
        (&answer["behavior"], &answer["updatedInput"]),
        (&json!("allow"), &input)
    );
}

#[test]
fn what_its_card_cannot_show_is_not_even_noted() {
    let seen = read_run().seen;
    let with = |mut input: Value, key: &str, value: Value| {
        input[key] = value;
        input
    };
    for (tool, input) in [
        // Editing someone's comment, or one few would see.
        (
            "addCommentToJiraIssue",
            with(comment("a"), "commentId", json!("9")),
        ),
        (
            "addCommentToJiraIssue",
            with(comment("a"), "commentVisibility", json!({ "type": "role" })),
        ),
        (
            "addCommentToJiraIssue",
            with(comment("{}"), "contentFormat", json!("adf")),
        ),
        (
            "addCommentToJiraIssue",
            with(comment("a"), "issueIdOrKey", json!("10001")),
        ),
        ("addCommentToJiraIssue", comment("")),
        ("addCommentToJiraIssue", comment(&"a".repeat(8_001))),
        // A move with more than the move, or to a state it did not read.
        (
            "transitionJiraIssue",
            with(to_review(), "fields", json!({ "resolution": 1 })),
        ),
        (
            "transitionJiraIssue",
            with(to_review(), "transition", json!({ "id": "99" })),
        ),
        (
            "transitionJiraIssue",
            with(to_review(), "transition", json!({ "id": "21", "x": 1 })),
        ),
        ("editJiraIssue", json!({ "issueIdOrKey": "PROJ-12" })),
        (
            "editJiraIssue",
            json!({ "issueIdOrKey": "PROJ-12", "fields": [{ "name": "a" }] }),
        ),
        (
            "createJiraIssue",
            json!({ "projectKey": "PROJ", "issueTypeName": "Task" }),
        ),
        (
            "createJiraIssue",
            json!({ "projectKey": "PROJ", "summary": "a", "description": { "type": "doc" } }),
        ),
        (
            "createJiraIssue",
            json!({ "projectKey": "PROJ", "summary": "a", "transition": { "id": "2" } }),
        ),
    ] {
        assert!(read_change(tool, &input, &seen).is_err(), "{tool} {input}");
    }
}

#[test]
fn an_edit_shows_each_field_before_and_after() {
    let seen = read_run().seen;
    let rows = |fields: Value| {
        let input = json!({ "cloudId": CLOUD, "issueIdOrKey": "PROJ-12", "fields": fields });
        read_change("editJiraIssue", &input, &seen).unwrap().rows
    };
    let row = |name: &str, before: Option<&str>, after: &str| Row {
        name: name.into(),
        before: before.map(str::to_owned),
        after: after.into(),
    };
    assert_eq!(
        rows(
            json!({ "priority": { "name": "High" }, "assignee": { "accountId": "u1" }, "customfield_1": null, "labels": ["a", "b"] })
        ),
        [
            row("priority", Some("Medium"), "High"),
            row("assignee", Some("Ana"), "Ana"),
            row("customfield_1", None, ""),
            row("labels", None, "a, b"),
        ]
    );
    // The other connector's way.
    assert_eq!(
        rows(json!([{ "name": "priority", "value": "High" }])),
        [row("priority", Some("Medium"), "High")]
    );
    // More than a name: all of it, as it goes.
    assert_eq!(
        rows(json!({ "a": { "name": "x", "add": 1 } }))[0].after,
        r#"{"name":"x","add":1}"#
    );
}

#[test]
fn a_name_is_shown_only_when_it_is_all_that_goes() {
    let seen = read_run().seen;
    for odd in [
        json!({ "self": "x", "accountId": "other", "displayName": "Ana" }),
        json!({ "id": "u1", "accountId": "other" }),
        json!({ "id": "1", "name": "Low" }),
    ] {
        assert_eq!(change::words_of(&odd, &seen), odd.to_string());
    }
    assert_eq!(change::words_of(&json!("u1"), &seen), "u1");
}

#[test]
fn a_change_goes_only_to_a_site_of_yours_named_when_there_are_two() {
    let mut seen = read_run().seen;
    let on = |cloud: &str, seen: &Seen| {
        let mut input = comment("a");
        input["cloudId"] = json!(cloud);
        read_change("addCommentToJiraIssue", &input, seen).map(|c| c.site)
    };
    for yours in [CLOUD, "acme", "https://acme.atlassian.net/jira"] {
        assert_eq!(on(yours, &seen), Ok(None), "{yours}");
    }
    assert!(on("evil.example", &seen).is_err() && on("", &seen).is_err());
    seen.keep(
        "getAccessibleAtlassianResources",
        &json!({}),
        &json!([{ "id": "2", "url": "https://other.atlassian.net" }]),
    );
    assert_eq!(on("2", &seen), Ok(Some("other.atlassian.net".into())));
}

#[test]
fn stopped_it_reads_nothing_anymore() {
    let mut run = Run::new(item());
    run.read(&uses(
        "a",
        "getJiraIssue",
        &json!({ "issueIdOrKey": "PROJ-1" }),
    ));
    run.stop();
    assert!(run.item.steps.is_empty());
}

#[test]
fn a_new_card_shows_all_it_would_have() {
    let seen = read_run().seen;
    let input = json!({ "cloudId": CLOUD, "projectKey": "PROJ", "issueTypeName": "Task", "summary": "Trocar a chave", "description": "Vence em janeiro.", "assignee_account_id": "u1", "additional_fields": { "labels": ["infra"] } });
    let change = read_change("createJiraIssue", &input, &seen).unwrap();
    assert_eq!(
        (change.kind, change.key.as_str(), change.title.as_str()),
        (Kind::Create, "PROJ", "Trocar a chave")
    );
    assert_eq!(change.text.as_deref(), Some("Vence em janeiro."));
    let rows: Vec<(&str, &str)> = change
        .rows
        .iter()
        .map(|r| (r.name.as_str(), r.after.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("issuetype", "Task"),
            ("assignee", "Ana"),
            ("labels", "infra")
        ]
    );
}

#[test]
fn a_text_someone_wrote_names_no_card() {
    let mut seen = Seen::default();
    let input = json!({ "cloudId": CLOUD, "issueIdOrKey": "PROJ-15" });
    let mut one = card("PROJ-15", "Revisar alertas", "Aberto");
    one["fields"]["description"] =
        json!({ "type": "doc", "content": [card("PROJ-12", "Outro nome", "Aberto")] });
    seen.keep("getJiraIssue", &input, &one);
    assert_eq!(
        seen.field(CLOUD, "PROJ-15", "summary").as_deref(),
        Some("Revisar alertas")
    );
    assert_eq!(seen.field(CLOUD, "PROJ-12", "summary"), None);
    // Another site's card by the same key is another card.
    assert_eq!(seen.field("other", "PROJ-15", "summary"), None);
    assert_eq!(seen.page(CLOUD, "PROJ-15"), None);
    // Asked by its address, that alone makes no site yours.
    let by_host = json!({ "cloudId": "acme.atlassian.net" });
    let found = json!({ "issues": { "nodes": [card("PROJ-9", "Certificado", "Aberto")] } });
    seen.keep("searchJiraIssuesUsingJql", &by_host, &found);
    assert!(seen.sites.is_empty());
    seen.keep(
        "getAccessibleAtlassianResources",
        &json!({}),
        &json!([{ "id": CLOUD, "url": "https://acme.atlassian.net" }]),
    );
    // The sites' own list, in either connector's shape, and a search.
    seen.keep(
        "searchJiraIssuesUsingJql",
        &json!({ "cloudId": "acme.atlassian.net" }),
        &json!({ "issues": { "nodes": [card("PROJ-9", "Certificado", "Aberto")] } }),
    );
    assert_eq!(
        seen.field("https://acme.atlassian.net/jira", "PROJ-9", "summary")
            .as_deref(),
        Some("Certificado")
    );
    assert_eq!(
        seen.page("acme.atlassian.net", "PROJ-9").as_deref(),
        Some("https://acme.atlassian.net/browse/PROJ-9")
    );
}

#[test]
fn only_your_sites_pages_are_links() {
    let sites = BTreeSet::from(["acme.atlassian.net".to_owned()]);
    let lines = read_answer(
        "## Dois cards\n\n- **[PROJ-9](https://acme.atlassian.net/browse/PROJ-9)** parado, `v<1>`\n- [clique](https://evil.example/a) 2 ** 3",
        &sites,
    );
    assert_eq!(lines.len(), 3);
    assert!(!lines[0].item && lines[1].item);
    assert_eq!(lines[0].pieces[0].text, "Dois cards");
    let first = &lines[1].pieces;
    assert_eq!((first[0].text.as_str(), first[0].strong), ("PROJ-9", true));
    assert_eq!(
        first[0].url.as_deref(),
        Some("https://acme.atlassian.net/browse/PROJ-9")
    );
    assert!(first[2].code && first[2].text == "v<1>");
    assert_eq!(
        (lines[2].pieces[0].text.as_str(), &lines[2].pieces[0].url),
        ("clique", &None)
    );
    assert_eq!(lines[2].pieces[1].text, " 2 ** 3");
    for bad in [
        "http://acme.atlassian.net/a",
        "https://acme.atlassian.net.evil.example/a",
        "https://eu@acme.atlassian.net/a",
        "https://acme.atlassian.net:80/a",
        "https://evil.example/acme.atlassian.net",
        "https://acme.atlassian.net\\@evil.example",
        "https://acme.atlassian.net/\"a",
        "file:///etc/passwd",
    ] {
        assert!(!is_page(bad, &sites), "{bad}");
    }
    for odd in [
        "",
        "[",
        "[a](",
        "**",
        "`",
        "[](https://acme.atlassian.net/x)",
        "é**é",
    ] {
        let _ = read_answer(odd, &sites);
    }
}

#[test]
fn a_searchs_link_keeps_its_parentheses() {
    let sites = BTreeSet::from(["acme.atlassian.net".to_owned()]);
    let url = "https://acme.atlassian.net/issues/?jql=(assignee%20%3D%20currentUser()%20AND%20%22Request%20Type%22%20is%20not%20EMPTY)";
    let lines = read_answer(
        &format!("- 12 abertos ([Ver no Jira]({url})). E [mais]({url})"),
        &sites,
    );
    let said: Vec<_> = lines[0]
        .pieces
        .iter()
        .map(|p| (p.text.as_str(), p.url.as_deref()))
        .collect();
    assert_eq!(
        said,
        [
            ("12 abertos (", None),
            ("Ver no Jira", Some(url)),
            ("). E ", None),
            ("mais", Some(url)),
        ]
    );
    // One left open, or a break before it closes: the link ends at the first.
    for rest in ["", " e (outro)"] {
        let line = format!("[a](https://acme.atlassian.net/(x){rest}");
        assert_eq!(
            read_answer(&line, &sites)[0].pieces[0].url.as_deref(),
            Some("https://acme.atlassian.net/(x")
        );
    }
}

#[test]
fn a_new_question_takes_the_last_ones_along() {
    let mut done = item();
    done.state = State::Done;
    done.said = "Parado há 8 dias.".into();
    let mut all = vec![done.clone(); EARLIER + 3];
    all[0].said = "a mais antiga".into();
    all.push(item());
    let line = first_message("e o outro?", &all, "2026-12-16");
    assert!(!line.contains('\n') && line.contains("2026-12-16") && line.contains("e o outro?"));
    assert_eq!(line.matches("Parado há 8 dias.").count(), EARLIER);
    assert!(!line.contains("a mais antiga"));
    assert!(!first_message("oi", &[], "2026-12-16").contains("Earlier"));
    assert_eq!(clean_ask("  oi\0 ").as_deref(), Some("oi"));
    assert!(clean_ask(" ").is_none() && clean_ask(&"a".repeat(MAX_ASK + 1)).is_none());
}

#[test]
fn a_question_you_rewrote_takes_its_place_unless_jira_changed() {
    let change = read_run().item.changes;
    assert!(change.is_empty());
    let mut items: Vec<Item> = (1..=4).map(|id| Item::new(id, "a".into())).collect();
    for item in &mut items {
        item.state = State::Done;
    }
    assert_eq!((kept(&items, 2), kept(&items, 4)), (1, 3));
    // Not there anymore: the new one comes last.
    assert_eq!((kept(&items, 9), kept(&[], 1)), (4, 0));

    let mut run = read_run();
    asks(&mut run, "c", &old("addCommentToJiraIssue"), &comment("oi"));
    let change = run.item.changes[0].clone();
    for (state, made, stay) in [
        (State::Done, Some(true), 4),
        (State::Failed, Some(true), 4),
        // Jira never said.
        (State::Failed, None, 4),
        (State::Done, Some(false), 1),
        (State::Refused, None, 1),
        (State::Stopped, None, 1),
    ] {
        items[2].state = state;
        items[2].changes = vec![Change {
            made,
            ..change.clone()
        }];
        assert_eq!(kept(&items, 2), stay, "{state:?} {made:?}");
        // What came before it does not count.
        assert_eq!(kept(&items, 4), 3);
    }

    // Told with the next question, however many came since.
    let mut all = vec![items[0].clone(); EARLIER + 3];
    all[0].changes = vec![Change {
        made: Some(true),
        ..change
    }];
    let line = first_message("de novo", &all, "2026-12-16");
    assert!(line.contains("PROJ-12: made"));
    assert_eq!(line.matches("changes").count(), EARLIER + 1);
}

#[test]
fn it_ends_once_with_why() {
    let mut run = Run::new(item());
    run.read(&ended(false, "\nInvalid API key\nmore"));
    assert_eq!(run.item.error.as_deref(), Some("Invalid API key"));
    run.fail(TIMEOUT);
    run.read(&ended(true, "x"));
    assert_eq!(
        (run.item.state, run.item.error.as_deref()),
        (State::Failed, Some("Invalid API key"))
    );
    let mut run = Run::new(item());
    run.stop();
    run.read(&ended(false, "killed"));
    assert_eq!((run.item.state, run.item.error), (State::Stopped, None));
    for odd in [
        "",
        "{",
        "[]",
        "1",
        r#"{"type":"assistant"}"#,
        r#"{"type":"control_request"}"#,
        r#"{"type":"user","message":{"content":"a"}}"#,
    ] {
        assert!(Run::new(item()).read(odd).is_none());
    }
    // Another question of its control channel is refused, not left waiting.
    let other =
        r#"{"type":"control_request","request_id":"r","request":{"subtype":"elicitation"}}"#;
    assert!(Run::new(item()).read(other).unwrap().contains("\"error\""));
}
