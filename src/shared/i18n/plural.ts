/** A count and its word: "1 file", "3 files". */
export const many = (n: number, one: string, more: string): string => `${n} ${n === 1 ? one : more}`;
/** The English plural that only adds an s. */
export const plural = (n: number, text: string): string => (n === 1 ? text : `${text}s`);
