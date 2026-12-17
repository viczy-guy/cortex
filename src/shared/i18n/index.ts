/**
 * Every text the user sees, in English and in Portuguese (#154): the tables
 * are `en.ts` and `pt.ts`, which share their keys and shapes; TypeScript refuses
 * a text missing in either, and `npm run check` runs it. A new text goes in both.
 */

import { en, type Messages } from "./en";
import { pt } from "./pt";

export type Language = "en" | "pt";
export type Key = keyof Messages;

const TABLES: Record<Language, Messages> = { en, pt };
let current: Language = "en";

export function language(): Language {
  return current;
}

/** Every text after this is in `lang`; the page says so to assistive tech. */
export function setLanguage(lang: Language): void {
  current = lang;
  document.documentElement.lang = lang === "pt" ? "pt-BR" : "en";
}

type Args<K extends Key> = Messages[K] extends (...args: infer A) => string ? A : [];

/** The text of `key` in the current language. */
export function t<K extends Key>(key: K, ...args: Args<K>): string {
  const text: unknown = TABLES[current][key];
  return typeof text === "function" ? (text as (...values: unknown[]) => string)(...args) : (text as string);
}

/**
 * Rust's own fixed messages (src-tauri, and cortex-core's step labels), in
 * Portuguese; anything else (a path, the system's own words) is shown as it
 * came.
 */
const FROM_RUST: Record<string, string> = {
  "Pick a folder inside your home.": "Escolha uma pasta dentro da sua pasta pessoal.",
  "Pick a folder of your projects: Cleanup never looks into the system's or the apps' own.": "Escolha uma pasta dos seus projetos: a Limpeza nunca olha as do sistema nem as dos apps.",
  "Ferlo never looks into an Obsidian vault.": "O Ferlo nunca olha dentro de um vault do Obsidian.",
  "Too many folders.": "Pastas demais.",
  "sign in again": "entre de novo",
  "GitHub requests failed": "As consultas ao GitHub falharam",
  "GitHub CLI (gh) not found": "GitHub CLI (gh) não encontrado",
  "GitHub CLI not found": "GitHub CLI não encontrado",
  "GitHub CLI installer is unavailable": "O instalador do GitHub CLI não está disponível",
  "GitHub CLI is already installed": "O GitHub CLI já está instalado",
  "GitHub integration is off": "A integração com o GitHub está desligada",
  "URL is not in the current GitHub summary": "O link não está no resumo atual do GitHub",
  "a GitHub task is already running": "uma tarefa do GitHub já está em andamento",
  "invalid GitHub login": "login do GitHub inválido",
  "GitHub request failed": "o pedido ao GitHub falhou",
  "Write the text first.": "Escreva o texto antes.",
  "The text is too long.": "O texto está longo demais.",
  "That GitHub account is not connected.": "Essa conta do GitHub não está conectada.",
  "A suggestion is already being sent.": "Uma sugestão já está sendo enviada.",
  "Unknown suggestion.": "Sugestão desconhecida.",
  "Something else is being sent to GitHub.": "Outra coisa está sendo enviada ao GitHub.",
  "That pull request no longer asks for your review.": "Esse PR não pede mais a sua revisão.",
  "That plan moved on GitHub since.": "Esse plan mudou no GitHub desde então.",
  "That comment is no longer in sight.": "Esse comentário não está mais à vista.",
  "That pull request is no longer in sight.": "Esse PR não está mais à vista.",
  "Ferlo could not keep that choice.": "O Ferlo não conseguiu guardar essa escolha.",
  "The reply was undone.": "A resposta foi desfeita.",
  "unexpected reply ticket": "pedido de resposta inesperado",
  "Too many replies are waiting.": "Respostas demais esperando.",
  "Unknown tab order.": "Ordem de abas desconhecida.",
  "too many hidden GitHub accounts": "contas do GitHub ocultas demais",
  "Unknown notice.": "Aviso desconhecido.",
  "That task is no longer there.": "Essa tarefa não existe mais.",
  "There are too many tasks.": "Há tarefas demais.",
  "Write what the task is.": "Escreva o que é a tarefa.",
  "That is not a day or an hour.": "Não entendi o dia ou a hora. Exemplo: 20/12 às 15h.",
  "The tasks file is too big.": "O arquivo das tarefas está grande demais.",
  "could not restore the previous active GitHub account": "não foi possível voltar à conta do GitHub que estava ativa",
  "unexpected response from gh": "resposta inesperada do gh",
  "gh returned no usable token": "o gh não devolveu um token utilizável",
  "gh timed out": "o gh demorou demais",
  "gh output timed out": "a saída do gh demorou demais",
  "gh response too large": "resposta do gh grande demais",
  "gh worker failed": "a consulta ao gh falhou",
  "missing gh stdout": "o gh não deu saída",
  "missing gh stderr": "o gh não deu saída de erro",
  "The settings file changed since you reviewed it. Review it again.": "O arquivo de configurações mudou depois que você o revisou. Revise de novo.",
  "executable has no parent directory": "o executável não tem pasta",
  "relay path has no parent": "o caminho do relay não tem pasta",
  "cannot determine the home directory": "não foi possível achar a pasta de início",
  "This copy of Ferlo cannot open at login.": "Esta cópia do Ferlo não pode abrir ao iniciar a sessão.",
  "island window not found": "janela da ilha não encontrada",
  "opening screen not found": "tela de abertura não encontrada",
  "Unknown island position.": "Posição da ilha desconhecida.",
  "Unknown screen.": "Tela desconhecida.",
  "Unknown mascot.": "Mascote desconhecido.",
  "Unknown sound family.": "Família de sons desconhecida.",
  "The volume goes from 0 to 100.": "O volume vai de 0 a 100.",
  "Unknown choice.": "Escolha desconhecida.",
  "A Client ID has 32 letters and numbers. Copy it again from your app’s page.": "O Client ID tem 32 letras e números. Copie de novo na página do seu app.",
  "Ferlo could not get ready for the site’s answer. Try again.": "O Ferlo não conseguiu se preparar para a resposta do site. Tente de novo.",
  "You did not let Ferlo in on Spotify’s page.": "Você não autorizou o Ferlo na página do Spotify.",
  "Spotify’s page did not answer in five minutes. Try again.": "A página do Spotify não respondeu em cinco minutos. Tente de novo.",
  "Spotify’s site did not finish the sign-in. Try again.": "O site do Spotify não terminou a entrada. Tente de novo.",
  "The Mac’s Keychain did not let go of the key: you are still signed in.": "As Chaves do Mac não soltaram a chave: você continua conectado.",
  "The Mac’s Keychain did not keep the key: you are not signed in.": "As Chaves do Mac não guardaram a chave: você não está conectado.",
  "Not a color.": "Isso não é uma cor.",
  "Unknown color.": "Cor desconhecida.",
  "Unknown switch.": "Chave desconhecida.",
  "Unknown layout.": "Disposição desconhecida.",
  "Unknown place.": "Lugar desconhecido.",
  "Unknown tab.": "Aba desconhecida.",
  "No island.": "A ilha não está aberta.",
  "Too dark to show on the island.": "Escura demais para aparecer na ilha.",
  "Unknown language.": "Idioma desconhecido.",
  "Answer the waiting cards first.": "Responda antes os cartões que estão esperando.",
  "No update is ready.": "Nenhuma atualização está pronta.",
  "has a question for you": "tem uma pergunta para você",
  "subagent started": "subagente começou",
  "subagent finished": "subagente terminou",
};
/** The ones with a value inside; applied in turn, so one may wrap another. */
const FROM_RUST_PATTERNS: [RegExp, string][] = [
  [/^cannot save preferences: /, "não foi possível salvar as preferências: "],
  [/^Preferences could not be read; nothing saved\.$/, "Não foi possível ler as preferências; nada foi salvo."],
  [/^cannot save rules: /, "não foi possível salvar as regras: "],
  [/^cannot read (.+?): /, "não foi possível ler $1: "],
  [/it was changed outside Ferlo\. Delete it from Ferlo's data folder and choose your folders again; until then no folder is listed\.$/, "ele foi mudado fora do Ferlo. Apague-o da pasta de dados do Ferlo e escolha as suas pastas de novo; até lá, nenhuma pasta é listada."],
  [/^cannot write (.+?): /, "não foi possível gravar $1: "],
  [/^cannot follow the link (.+?): /, "não foi possível seguir o link $1: "],
  [/^relay not found at (.+?): /, "relay não encontrado em $1: "],
  [/^backup failed: /, "o backup falhou: "],
  [/^write failed: /, "a gravação falhou: "],
  [/^registry error /, "erro no registro "],
  [/^(.+) is not valid JSON \((.*)\)\. Fix it first\.$/s, "$1 não é um JSON válido ($2). Corrija antes."],
  [/^Update check failed: /, "A busca por atualização falhou: "],
  [/^Update check took too long$/, "A busca por atualização demorou demais"],
  [/^Update failed: /, "A atualização falhou: "],
  [/^Update (\S+) took too long to download$/, "A atualização $1 demorou demais para baixar"],
  [/^Update (\S+) rejected: /, "A atualização $1 foi recusada: "],
  [/^Update (\S+) is too large$/, "A atualização $1 é grande demais"],
  [/^Update (\S+) not saved: /, "A atualização $1 não foi salva: "],
  [/the saved update is missing or too large$/, "a atualização salva não está no disco ou é grande demais"],
  [/\. The removed rules come back when Ferlo restarts\.$/, ". As regras removidas voltam quando o Ferlo reiniciar."],
];

export function fromRust(message: string): string {
  if (current === "en") return message;
  return FROM_RUST[message] ?? FROM_RUST_PATTERNS.reduce((text, [english, portuguese]) => text.replace(english, portuguese), message);
}
