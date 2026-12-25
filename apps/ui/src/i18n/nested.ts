// A catalogue sentence whose values may be `Words`: their parts replace the
// stand-ins, so what a plugin declared inside keeps its own direction run.

import { sentence } from "./locale";
import { Sentence, type SentencePart, type Words } from "./sentence";

const PARTS = (words: Words): readonly SentencePart[] => (typeof words === "string" ? [{ text: words, isValue: false }] : words.parts);

function standIn(key: string, others: readonly string[]): string {
  let token = `\uE000${key}\uE001`;
  while (others.some((text) => text.includes(token))) {
    token = `\uE000${token}\uE001`;
  }
  return token;
}

export function sentenceWith(id: string, args: Readonly<Record<string, string | Words>>): Sentence {
  const texts = Object.values(args).map((value) => (typeof value === "string" ? value : value.text));
  const nested = new Map<string, Words>();
  const flat: Record<string, string> = {};
  for (const [key, value] of Object.entries(args)) {
    const isWords = typeof value !== "string";
    flat[key] = isWords ? standIn(key, texts) : value;
    if (isWords) nested.set(flat[key] ?? "", value);
  }
  const built = sentence(id, flat);
  return new Sentence(built.parts.flatMap((part) => (part.isValue && nested.has(part.text) ? PARTS(nested.get(part.text) as Words) : [part])));
}
