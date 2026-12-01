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
import box from "./news/v0.11.0-box.jpg";
import explain from "./news/v0.11.0-explain.jpg";
import reviewer from "./news/v0.11.0-reviewer.jpg";
import terminal from "./news/v0.11.0-terminal.jpg";
import planned from "./news/v0.11.2-box.jpg";
import fan from "./news/v0.11.2-fan.jpg";
import grip from "./news/v0.11.3-grip.jpg";
import modes from "./news/v0.11.3-mode.jpg";
import plan from "./news/v0.11.3-plan.jpg";
import conversations from "./news/v0.11.4-chat.jpg";
import ring from "./news/v0.11.4-ring.jpg";
import skillsPage from "./news/v0.11.4-skills.jpg";

type Text = Record<Language, string>;

export interface Release {
  version: string;
  /** The release day, as `YYYY-MM-DD`. */
  date: string;
  /** What there is to see, one to four. */
  items: { title: Text; text: Text; image?: string }[];
  fixes: Text[];
}

export const RELEASES: Release[] = [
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
        text: {
          en: "Each agent at work shows its icon with a ring of its color turning round it, and the icon itself tells when it finished, needs you or failed; the reviewer's ring turns in its own color. In Settings → Personalization: Icon in a ring, Mascot at work, Light round the edge or Only the notices.",
          pt: "Cada agente trabalhando mostra o ícone com um anel da cor dele girando em volta, e o próprio ícone avisa quando terminou, precisa de você ou falhou; o anel do revisor gira na cor dele. Em Ajustes → Personalização: Ícone com anel, Mascote trabalhando, Luz na borda ou Só os avisos.",
        },
      },
      {
        image: skillsPage,
        title: { en: "Skills and plugins", pt: "Skills e plugins" },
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
        text: {
          en: "Under the field, on the right, the mode: Manual, Edit automatically, Plan or Auto (the Codex has the last three). The model menu is the agent's own list, with the effort as dots and, for Claude Code, Ultracode. Each agent's last model, mode and effort are remembered.",
          pt: "Embaixo do campo, à direita, o modo: Manual, Editar sozinho, Planejar ou Automático (o Codex tem os três últimos). O menu de modelo é a lista do próprio agente, com o esforço em bolinhas e, no Claude Code, o Ultracode. O último modelo, modo e esforço de cada agente ficam guardados.",
        },
      },
      {
        image: plan,
        title: { en: "Plan first, then run it", pt: "Planeje antes, execute depois" },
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
        text: {
          en: "Who answers are round icons, the one answering now with a ring of its color, and you write in one field with its icon. New icons for Claude Code and Codex. The mini reviewer, switched on, says what it looks at, or what it misses to run; Adjust… opens its settings.",
          pt: "Quem responde são ícones redondos, o que vai responder com um anel da cor dele, e você escreve num campo só, com o ícone dele. Ícones novos para o Claude Code e o Codex. O mini revisor, ligado, diz o que olha, ou o que falta para rodar; Ajustar… abre os ajustes dele.",
        },
      },
      {
        image: fan,
        title: { en: "Three ways to call the agents", pt: "Três jeitos de chamar os agentes" },
        text: {
          en: "In Settings → Personalization: Row, One field (its icon, or Tab, shows who can answer) or Fan, where the icons come out of the closed island in an arc (a column at the sides).",
          pt: "Em Ajustes → Personalização: Fileira, Um campo só (o ícone dele, ou Tab, mostra quem pode responder) ou Leque, em que os ícones saem da ilha fechada, em arco (em coluna nas laterais).",
        },
      },
    ],
    fixes: [],
  },
  {
    version: "0.11.1",
    date: "2026-11-30",
    items: [],
    fixes: [
      {
        en: "macOS: with the dark icon style, the mascot's eyes vanished from Ferlo's icon in the Dock. They are now a shade apart from the background, which the system darkens.",
        pt: "macOS: com o estilo de ícones escuro, os olhos do mascote sumiam do ícone do Ferlo no Dock. Agora eles têm um tom diferente do fundo, que o sistema escurece.",
      },
    ],
  },
  {
    version: "0.11.0",
    date: "2026-11-30",
    items: [
      {
        image: box,
        title: { en: "Ask from the island", pt: "Peça pela ilha" },
        text: {
          en: "A click on the mascot opens a box: pick Claude Code or Codex, the folder and the model, write what you need and press Enter. It runs with your own CLI and account; Claude Code's permissions come as cards; a notice says when it ends, and the whole answer is in the new Requests tab.",
          pt: "Um clique no mascote abre uma caixa: escolha o Claude Code ou o Codex, a pasta e o modelo, escreva o que precisa e aperte Enter. Roda com o seu próprio CLI e a sua conta; as permissões do Claude Code chegam como cartões; um aviso diz quando termina, e a resposta inteira fica na nova aba Pedidos.",
        },
      },
      {
        image: terminal,
        title: { en: "A terminal in the island", pt: "Um terminal na ilha" },
        text: {
          en: "The terminal icon in the box opens your own shell, inside the island; ⤢ makes it taller. It keeps running while the island folds; End closes it.",
          pt: "O ícone do terminal na caixa abre o seu próprio shell, dentro da ilha; ⤢ deixa ele mais alto. Ele continua rodando com a ilha recolhida; Encerrar fecha.",
        },
      },
      {
        image: explain,
        title: { en: "Explain a plan", pt: "Explicar um plan" },
        text: {
          en: "Explain on an Atlantis plan's card asks Claude Code, with no tools, what changes, what is risky and whether it can be undone.",
          pt: "Explicar no cartão de um plan do Atlantis pergunta ao Claude Code, sem ferramentas, o que muda, o que é arriscado e se dá para voltar atrás.",
        },
      },
      {
        image: reviewer,
        title: { en: "A mini reviewer (experimental)", pt: "Um mini revisor (experimental)" },
        text: {
          en: "Switched on in the box, it reads what a Claude Code request changed and lists what it found; Ask to fix puts its points in the box. It only reads. Its name, color and rules are in Settings → Agents.",
          pt: "Ligado na caixa, ele lê o que um pedido ao Claude Code mudou e lista o que achou; Pedir para corrigir põe os pontos na caixa. Ele só lê. Nome, cor e regras ficam em Ajustes → Agentes.",
        },
      },
    ],
    fixes: [],
  },
];
