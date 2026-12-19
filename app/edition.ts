// The edition the app serves, from its record, bundled at build time as `virtual:edition`
// (docs/architecture.md#editions). Every mode serves the deployed edition, VITE_EDITION in
// app/.env.deploy (set by `tools/edition.py cut --update-env`; the environment wins, say to preview a
// cut edition), except mode `engine`, which serves `dev`: `npm run dev:engine` and the e2e build
// (docs/decisions/0054-app-dev-on-the-deployed-edition.md). Only mode `engine` serves `dev`, so a
// deploy never does (docs/decisions/0048-deployed-site-on-v1-rc-editions.md).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { parse } from "smol-toml";
import { loadEnv, type Plugin } from "vite";

/** The self-test's golden values: the address find gives its sample, and the coder fingerprint of
 * decoding that address (docs/decisions/0066-self-test-golden-values-in-the-record.md). */
export interface Golden {
  address: string;
  fingerprint: number;
}

/** What the app needs of an edition: its name, its engine build and its GGUF, by SHA-256, the
 * GGUF's name in the record, for the boot screen, and the self-test's golden values, if it has them. */
export interface Edition {
  name: string;
  model: string;
  /** The `.wasm`'s SHA-256; empty for a dev engine not built yet. */
  engine: string;
  gguf: string;
  selftest?: Golden;
}

const RECORDS = new URL("../editions/", import.meta.url);
const ID = "virtual:edition";

/** The mode that serves `dev`, on the dev engine. */
export const ENGINE_MODE = "engine";

/** app/.env.deploy's settings, the environment winning, whatever the mode. */
export const deployEnv = (): Record<string, string> =>
  loadEnv("deploy", fileURLToPath(new URL(".", import.meta.url)), "VITE_");

/** The edition a build in `mode` serves, given `env` (deployEnv's). */
export function editionName(mode: string, env: Record<string, string | undefined>): string {
  if (mode === ENGINE_MODE) return "dev";
  const name = env.VITE_EDITION;
  if (!name || name === "dev") {
    throw new Error(
      "VITE_EDITION in app/.env.deploy names the edition to serve (tools/edition.py cut --update-env); " +
        `dev is served only in mode ${ENGINE_MODE} (npm run dev:engine)`,
    );
  }
  if (!/^[a-z0-9.-]+$/.test(name)) throw new Error(`VITE_EDITION: not an edition name: ${name}`);
  return name;
}

interface EditionRecord {
  gguf?: { name?: string; sha256?: string; publish?: boolean }[];
  engine?: { sha256?: string };
  selftest?: { address?: unknown; fingerprint?: unknown };
}

/** A record's [selftest], if it has one: an address, as find gives it, and an 8-digit hex fingerprint. */
function golden(name: string, selftest: EditionRecord["selftest"]): Golden | undefined {
  if (!selftest) return;
  const { address, fingerprint } = selftest;
  if (typeof address !== "string" || !/^[0-9a-v]+$/.test(address) || typeof fingerprint !== "string" || !/^[0-9a-f]{8}$/.test(fingerprint)) {
    throw new Error(`editions/${name}.toml: [selftest] needs an address (0-9a-v) and an 8-digit hex fingerprint`);
  }
  return { address, fingerprint: parseInt(fingerprint, 16) };
}

/** An edition from its record's text. The dev engine isn't pinned: it's the current build's. */
export function readEdition(name: string, record: string, devEngine?: string): Edition {
  const rec = parse(record) as EditionRecord;
  const published = (rec.gguf ?? []).filter((g) => g.publish);
  const [gguf] = published;
  if (published.length !== 1 || !gguf.sha256 || !gguf.name) {
    throw new Error(`editions/${name}.toml: needs exactly one published GGUF with its name and sha256`);
  }
  const engine = name === "dev" ? (devEngine ?? "") : rec.engine?.sha256;
  if (engine === undefined || (name !== "dev" && !engine)) {
    throw new Error(`editions/${name}.toml pins no engine: python tools/edition.py cut ${name}`);
  }
  const selftest = golden(name, rec.selftest);
  return { name, model: gguf.name, engine, gguf: gguf.sha256, ...(selftest && { selftest }) };
}

/** The path of an edition's record. */
export const recordPath = (name: string): string => fileURLToPath(new URL(`${name}.toml`, RECORDS));

/** An edition, from its record on disk. */
export const loadEdition = (name: string, devEngine?: string): Edition =>
  readEdition(name, readFileSync(recordPath(name), "utf-8"), devEngine);

/** Serves `virtual:edition`, its default export the `Edition` of this build's mode. */
export function edition(): Plugin {
  let name: string;
  let devEngine: string | undefined;
  return {
    name: "likely-edition",
    configResolved(config) {
      name = editionName(config.mode, deployEnv());
      devEngine = config.env.VITE_DEV_ENGINE_HASH;
    },
    resolveId: (id) => (id === ID ? `\0${ID}` : undefined),
    load(id) {
      if (id !== `\0${ID}`) return;
      // Read here, and watched, so the dev server picks up a record that `cut` just pinned.
      this.addWatchFile(recordPath(name));
      return `export default ${JSON.stringify(loadEdition(name, devEngine))};`;
    },
  };
}
