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
import agents from "./news/v0.10.0-agents.jpg";
import opening from "./news/v0.10.0-opening.jpg";
import personalization from "./news/v0.10.0-personalization.jpg";
import box from "./news/v0.11.0-box.jpg";
import explain from "./news/v0.11.0-explain.jpg";
import reviewer from "./news/v0.11.0-reviewer.jpg";
import terminal from "./news/v0.11.0-terminal.jpg";
import planned from "./news/v0.11.2-box.jpg";
import fan from "./news/v0.11.2-fan.jpg";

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
  {
    version: "0.10.1",
    date: "2026-11-29",
    items: [
      {
        title: { en: "Ferlo in your system too", pt: "Ferlo no seu sistema também" },
        text: {
          en: "The installed app is now called Ferlo: in the Start menu and the installed apps on Windows, in Applications on macOS, in the app menu on Linux. Your settings, your rules and your hooks stay as they were.",
          pt: "O app instalado agora se chama Ferlo: no menu Iniciar e nos apps instalados do Windows, em Aplicativos no macOS, no menu de apps do Linux. Seus ajustes, suas regras e seus hooks continuam como estavam.",
        },
      },
    ],
    fixes: [],
  },
  {
    version: "0.10.0",
    date: "2026-11-29",
    items: [
      {
        image: opening,
        title: { en: "Now called Ferlo, with a new opening", pt: "Agora se chama Ferlo, com uma abertura nova" },
        text: {
          en: "The app has a new name, a new icon and a short journey when you open it: the Earth, a road, and your mascot landing with the others behind it. A click skips it.",
          pt: "O app tem nome novo, ícone novo e uma viagem curta ao abrir: a Terra, uma estrada, e o seu mascote chegando com os outros atrás. Um clique pula.",
        },
      },
      {
        image: personalization,
        title: { en: "Personalization", pt: "Personalização" },
        text: {
          en: "A new page in Settings: nine new mascots, the main color, the Sticker's body and its bandana. The island stays black and each notice keeps its color.",
          pt: "Uma página nova nos Ajustes: nove mascotes novos, a cor principal, o corpo da Figurinha e a bandana. A ilha continua preta e cada aviso mantém a sua cor.",
        },
      },
      {
        image: agents,
        title: { en: "An icon for each agent", pt: "Um ícone para cada agente" },
        text: {
          en: "In place of the initials, each agent has a small drawing on its color; its name shows when you point at it.",
          pt: "No lugar da sigla, cada agente tem um desenho pequeno na cor dele; o nome aparece ao apontar.",
        },
      },
    ],
    fixes: [
      {
        en: "A downloaded update waits in a file, not in memory, and its signature is checked again before it installs.",
        pt: "A atualização baixada espera em um arquivo, não na memória, e a assinatura é conferida de novo antes de instalar.",
      },
    ],
  },
];
