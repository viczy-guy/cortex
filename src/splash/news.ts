/**
 * What's new in each version (#180), shown once after an update and from
 * Settings → About. Written with each release, in both languages: a text
 * missing in either fails `npm run check`. Nothing downloaded is shown.
 *
 * A release adds its entry on top and drops the oldest beyond `MAX_SHOWN`
 * (src/splash/versions.ts), with its images. An image is a release note's
 * picture squeezed to about 50 KB (a JPEG flattened on `--surface-solid`).
 * A version with no `items` is fixes only: the update screen stays as it
 * was, with a small "What changed" that opens this list.
 */

import type { Language } from "../shared/i18n";
import type { IslandTab, SettingsPage } from "../shared/ipc";
import planned from "./news/v0.11.2-box.jpg";
import fan from "./news/v0.11.2-fan.jpg";
import grip from "./news/v0.11.3-grip.jpg";
import modes from "./news/v0.11.3-mode.jpg";
import plan from "./news/v0.11.3-plan.jpg";
import conversations from "./news/v0.11.4-chat.jpg";
import ring from "./news/v0.11.4-ring.jpg";
import skillsPage from "./news/v0.11.4-skills.jpg";
import applied from "./news/v0.11.6-apply.jpg";
import history from "./news/v0.12.0-history.jpg";
import island from "./news/v0.12.0-island.jpg";
import mascot from "./news/v0.12.0-mascot.jpg";
import review from "./news/v0.12.0-review.jpg";

type Text = Record<Language, string>;
/** The island's tabs always there: PRs needs GitHub, and Atlantis a pull request it ran on since Ferlo started. */
type AlwaysTab = Extract<IslandTab, "notices" | "agents">;

export interface Release {
  version: string;
  /** The release day, as `YYYY-MM-DD`. */
  date: string;
  /** What there is to see, one to four; `where` it is, a page of Settings or a tab of the island ("See where it is ›", #265). */
  items: { title: Text; text: Text; image?: string; where?: { settings: SettingsPage } | { island: AlwaysTab } }[];
  fixes: Text[];
}

export const RELEASES: Release[] = [
  {
    version: "0.12.0",
    date: "2026-12-06",
    items: [
      {
        image: island,
        title: { en: "A new island", pt: "Uma ilha nova" },
        where: { island: "notices" },
        text: {
          en: "The tabs stay put: Notices and Agents always, PRs with GitHub, Atlantis once it runs on a pull request, each with its count in the color of the most urgent; drag one to move it. Each kind of notice has a box that says what it is, notices arrive in line, one after another, and a number on the mascot counts what you have not seen.",
          pt: "As abas ficam no lugar: Avisos e Agentes sempre, PRs com o GitHub, Atlantis assim que ele roda num PR, cada uma com a contagem na cor do mais urgente; arraste uma para mudá-la de lugar. Cada tipo de aviso tem uma caixa que diz o que ele é, os avisos chegam em fila, um depois do outro, e um número no mascote conta o que você ainda não viu.",
        },
      },
      {
        image: history,
        title: { en: "Every conversation, in Agents", pt: "Todas as conversas, em Agentes" },
        where: { island: "agents" },
        text: {
          en: "All lists every Claude Code and Codex conversation on this computer, by day, with a search. A click opens its history: what you wrote, the answers, each command and file; Continue goes on with it in the island's terminal. The box, now at the top of Agents, starts a new conversation with each message.",
          pt: "Todas lista cada conversa do Claude Code e do Codex neste computador, por dia, com busca. Um clique abre o histórico: o que você escreveu, as respostas, cada comando e arquivo; Continuar segue com ela no terminal da ilha. A caixa, agora no topo de Agentes, começa uma conversa nova a cada mensagem.",
        },
      },
      {
        image: review,
        title: { en: "GitHub, from the island", pt: "O GitHub pela ilha" },
        where: { settings: "github" },
        text: {
          en: "Mentions, comments and change requests arrive with the photo of who did it: change requests within seconds, the others usually within a minute. Approve… and Request changes… on a review request, Reply… on a comment, Run plan and Apply… on a pull request's Atlantis line: all go as your account, and a review or an apply asks first.",
          pt: "Menções, comentários e pedidos de mudança chegam com a foto de quem fez: pedidos de mudança em segundos, os outros em geral em até um minuto. Aprovar… e Pedir mudanças… num pedido de revisão, Responder… num comentário, Rodar plan e Aplicar… na linha do Atlantis de um PR: tudo vai como a sua conta, e uma revisão ou um apply pergunta antes.",
        },
      },
      {
        image: mascot,
        title: { en: "Your mascot has volume", pt: "O seu mascote tem volume" },
        where: { settings: "island" },
        text: {
          en: "Its face follows the mouse over a thicker body; clicks make it happy, dizzy or angry, each with its sound, and it comes in three sizes. Settings is new too: a sidebar with a search, previews for the choices, and a light look when the system is light.",
          pt: "O rosto segue o mouse sobre um corpo mais grosso; os cliques o deixam feliz, tonto ou bravo, cada um com o seu som, e ele vem em três tamanhos. Os Ajustes também são novos: uma barra lateral com busca, prévias para as escolhas e um visual claro quando o sistema está claro.",
        },
      },
    ],
    fixes: [
      {
        en: "Always is no longer offered for interpreters and package runners (python -c, node -e, npx…) or for a command that asks to run outside the sandbox. Rules saved for them stop applying.",
        pt: "Sempre não é mais oferecido para interpretadores e executores de pacotes (python -c, node -e, npx…) nem para um comando que pede para rodar fora do sandbox. As regras salvas para eles deixam de valer.",
      },
      {
        en: "An agent no longer waits almost two minutes for an answer Ferlo was never going to give.",
        pt: "Um agente não espera mais quase dois minutos por uma resposta que o Ferlo nunca ia dar.",
      },
      {
        en: "Windows: the request box no longer loses the keyboard while you type.",
        pt: "Windows: a caixa de pedido não perde mais o teclado enquanto você digita.",
      },
      {
        en: "A double click on an approval card no longer answers the next one too.",
        pt: "Um clique duplo num cartão de aprovação não responde mais o próximo também.",
      },
    ],
  },
  {
    version: "0.11.6",
    date: "2026-12-02",
    items: [
      {
        image: applied,
        title: { en: "What an apply did, in three numbers", pt: "O que o apply fez, em três números" },
        text: {
          en: "When an Atlantis apply ends, its card says what Terraform did: added, changed and destroyed, added up from every \"Apply complete!\" line Terraform writes in the apply's comments. When the comments read miss a project, it shows the plan's numbers, marked By the plan. The Applied notice says the three too.",
          pt: "Quando um apply do Atlantis termina, o cartão diz o que o Terraform fez: criados, mudados e destruídos, somados de cada linha \"Apply complete!\" que o Terraform escreve nos comentários do apply. Quando falta algum projeto nos comentários lidos, ele mostra os números do plan, marcados Pelo plan. O aviso Aplicado diz os três também.",
        },
      },
    ],
    fixes: [
      {
        en: "macOS: as the island folded, its bottom edge could stay drawn below it for a moment.",
        pt: "macOS: ao recolher, a ilha podia deixar a borda de baixo desenhada embaixo dela por um instante.",
      },
    ],
  },
  {
    version: "0.11.4",
    date: "2026-11-30",
    items: [
      {
        image: conversations,
        title: { en: "Conversations, with their names", pt: "Conversas, com nome" },
        text: {
          en: "The box goes on with the agent's last conversation; + New conversation, or another folder, starts one. The Requests tab is now Conversations: one row each, your messages and the answers inside, Go on here to pick one up, and Rename to give it a name, which the notices say.",
          pt: "A caixa continua a última conversa do agente; + Nova conversa, ou outra pasta, começa uma nova. A aba Pedidos virou Conversas: uma linha por conversa, com as suas mensagens e as respostas dentro, Continuar aqui para retomar uma e Renomear para dar um nome, que aparece nos avisos.",
        },
      },
      {
        image: ring,
        title: { en: "Who is working, with the island closed", pt: "Quem está trabalhando, com a ilha fechada" },
        where: { settings: "look" },
        text: {
          en: "Each agent at work shows its icon with a ring of its color turning round it, and the icon itself tells when it finished, needs you or failed; the reviewer's ring turns in its own color. In Settings → Personalization: Icon in a ring, Mascot at work, Light round the edge or Only the notices.",
          pt: "Cada agente trabalhando mostra o ícone com um anel da cor dele girando em volta, e o próprio ícone avisa quando terminou, precisa de você ou falhou; o anel do revisor gira na cor dele. Em Ajustes → Personalização: Ícone com anel, Mascote trabalhando, Luz na borda ou Só os avisos.",
        },
      },
      {
        image: skillsPage,
        title: { en: "Skills and plugins", pt: "Skills e plugins" },
        where: { settings: "skills" },
        text: {
          en: "A page in Settings lists what your agents have installed: Claude Code's plugins, skills and subagents, the Codex's skills and plugins, with what each is for and a search. Only shown: Ferlo changes nothing.",
          pt: "Uma página nos Ajustes mostra o que os seus agentes têm instalado: plugins, skills e subagentes do Claude Code, skills e plugins do Codex, com o que cada um faz e uma busca. Só para ver: o Ferlo não muda nada.",
        },
      },
    ],
    fixes: [],
  },
  {
    version: "0.11.3",
    date: "2026-11-30",
    items: [
      {
        image: modes,
        title: { en: "Mode, model and effort, as in Claude Code", pt: "Modo, modelo e esforço, como no Claude Code" },
        where: { island: "agents" },
        text: {
          en: "Under the field, on the right, the mode: Manual, Edit automatically, Plan or Auto (the Codex has the last three). The model menu is the agent's own list, with the effort as dots and, for Claude Code, Ultracode. Each agent's last model, mode and effort are remembered.",
          pt: "Embaixo do campo, à direita, o modo: Manual, Editar sozinho, Planejar ou Automático (o Codex tem os três últimos). O menu de modelo é a lista do próprio agente, com o esforço em bolinhas e, no Claude Code, o Ultracode. O último modelo, modo e esforço de cada agente ficam guardados.",
        },
      },
      {
        image: plan,
        title: { en: "Plan first, then run it", pt: "Planeje antes, execute depois" },
        where: { island: "agents" },
        text: {
          en: "In Plan, Claude Code only reads and writes a plan. Run the plan opens the box in Manual, in the same conversation, with the request to carry it out: your Enter sends it.",
          pt: "No Planejar, o Claude Code só lê e escreve um plano. Executar o plano abre a caixa no Manual, na mesma conversa, com o pedido para executá-lo: o seu Enter envia.",
        },
      },
      {
        image: grip,
        title: { en: "A larger island", pt: "Uma ilha maior" },
        text: {
          en: "Drag the two strokes in the open island's corner and it grows wider and taller. The size is kept; a double click puts it back as it came.",
          pt: "Arraste os dois riscos no canto da ilha aberta e ela fica mais larga e mais alta. O tamanho fica guardado; dois cliques voltam ao tamanho de fábrica.",
        },
      },
    ],
    fixes: [],
  },
  {
    version: "0.11.2",
    date: "2026-11-30",
    items: [
      {
        image: planned,
        title: { en: "The box, as it was planned", pt: "A caixa, como foi planejada" },
        where: { island: "agents" },
        text: {
          en: "Who answers are round icons, the one answering now with a ring of its color, and you write in one field with its icon. New icons for Claude Code and Codex. The mini reviewer, switched on, says what it looks at, or what it misses to run; Adjust… opens its settings.",
          pt: "Quem responde são ícones redondos, o que vai responder com um anel da cor dele, e você escreve num campo só, com o ícone dele. Ícones novos para o Claude Code e o Codex. O mini revisor, ligado, diz o que olha, ou o que falta para rodar; Ajustar… abre os ajustes dele.",
        },
      },
      {
        image: fan,
        title: { en: "Three ways to call the agents", pt: "Três jeitos de chamar os agentes" },
        where: { settings: "look" },
        text: {
          en: "In Settings → Personalization: Row, One field (its icon, or Tab, shows who can answer) or Fan, where the icons come out of the closed island in an arc (a column at the sides).",
          pt: "Em Ajustes → Personalização: Fileira, Um campo só (o ícone dele, ou Tab, mostra quem pode responder) ou Leque, em que os ícones saem da ilha fechada, em arco (em coluna nas laterais).",
        },
      },
    ],
    fixes: [],
  },
];
