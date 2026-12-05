# flujo

Motor de flujos SDD en Rust: **Propose → Spec → Tasks → Apply → Verify**.

> El flujo es un array, no un prompt. Claude ejecuta cada fase; qué fase va
> después lo decide el código.

## Requisitos
- Rust (`rustup`): https://rustup.rs
- Claude Code instalado y con sesión iniciada (`claude` en el terminal)
- El proyecto sobre el que trabajes debe ser un repo git

## Uso

```bash
# Probar el motor sin IA (no gasta tokens)
cargo run -- --mock feliz        # todo pasa
cargo run -- --mock revision     # Verify rechaza → vuelve a Apply → pasa
cargo run -- --mock atasco       # Verify rechaza siempre → para (código 5)
cargo run -- --mock repetido     # Apply falla igual dos veces → para (código 4)

# Con Claude de verdad, sobre un proyecto tuyo
cargo run -- --proyecto ../mi-app --cambio modo-oscuro \
             --idea "añadir modo oscuro" --tests "npm test"

cargo test                       # tests del propio motor
```

Los documentos de cada fase se guardan en `<proyecto>/.flujo/<cambio>/`:
`proposal.md`, `spec.md`, `tasks.md`, `verify.md`. El código lo escribe Apply
directamente en tu proyecto. **Revisa `git diff` antes de hacer commit.**

## Archivos

| Archivo | Qué hace |
|---|---|
| `src/main.rs` | Punto de entrada: lee parámetros, elige ejecutor, arranca el motor |
| `src/cli.rs` | Parámetros (`--proyecto`, `--idea`…) y dónde se guardan los documentos |
| `src/flow.rs` | **Los datos**: las fases y su configuración (`FLOW`) |
| `src/harness.rs` | **El motor**: la máquina de estados y las reglas de fallo |
| `src/executor.rs` | El trait `Executor`, el simulador y el gate de tests |
| `src/claude.rs` | El ejecutor real: llama a `claude -p` con los prompts de cada fase |

## Ideas para seguir aprendiendo
1. Añade una variante `OnFail::Skip` y deja que el compilador te diga dónde falta tratarla.
2. Guarda el `State` en `.flujo/<cambio>/state.json` (con `serde`) para poder reanudar.
3. Sustituye los prompts de `claude.rs` por los `SKILL.md` de SDD de gentle-ai.
4. Añade un `--dry-run` que imprima el plan (fases, modelos, permisos) sin ejecutar nada.
5. Añade una fase `CodeReview` antes de `Verify`, solo tocando `FLOW`.
