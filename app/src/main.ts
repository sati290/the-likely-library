// A skeleton page: cross-origin isolation, the dev edition's engine, and a probe of R2 under /w/.
import { loadEngine, r2Path } from "./engine/load";

const byId = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

byId<HTMLOutputElement>("isolated").value = String(self.crossOriginIsolated);

const engine = byId<HTMLOutputElement>("engine");
const devEngine = import.meta.env.VITE_DEV_ENGINE_HASH;
if (!devEngine) {
  engine.value = "not built: python tools/engine.py build";
} else {
  loadEngine("dev", devEngine).then(
    (e) => (engine.value = `loaded, cap ${e.CAP()} tokens`),
    (error: unknown) => (engine.value = `failed: ${String(error)}`),
  );
}

byId<HTMLFormElement>("probe").addEventListener("submit", async (event) => {
  event.preventDefault();
  const key = String(new FormData(event.target as HTMLFormElement).get("key"));
  const result = byId("result");
  try {
    const response = await fetch(r2Path(key), { headers: { Range: "bytes=0-3" } });
    const bytes = new Uint8Array(await response.arrayBuffer());
    result.textContent = [
      `${response.status} ${response.statusText}`,
      ...[...response.headers].map(([name, value]) => `${name}: ${value}`),
      "",
      `bytes: ${JSON.stringify(new TextDecoder().decode(bytes))}`,
    ].join("\n");
  } catch (error) {
    result.textContent = `failed: ${String(error)}`;
  }
});
