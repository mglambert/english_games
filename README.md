# Lexi — App Web Minimalista de Juegos de Idioma en Rust

Aplicación web minimalista, liviana y autocontenida escrita en **Rust** (`axum`) con interfaz HTML/CSS/JS embebida en un único binario (~1.8 MB en release).

## Ejecución

```bash
cargo run
```

Abre [http://127.0.0.1:3000](http://127.0.0.1:3000) en tu navegador y arrastra o selecciona un archivo de ejercicios desde `examples/` (o crea el tuyo propio).

Puedes cambiar host y puerto mediante variables de entorno:

```bash
HOST=0.0.0.0 PORT=8080 cargo run --release
```

## Formatos y tipos de juegos soportados

Se admiten archivos `.json`, `.toml`, `.yaml` y `.yml` con la misma estructura:

- **`fill_blank`**: Completar uno o más espacios marcados con `___` (escritura libre o banco opcional de `choices`, con soporte de múltiples respuestas aceptadas por hueco).
- **`order_words`**: Ordenar palabras/fragmentos de una oración (soporta `distractors` opcionales).
- **`order_sentences`**: Ordenar oraciones completas para construir un párrafo coherente (drag & drop + botones `↑`/`↓`).
- **`match_pairs`**: Emparejar dos columnas mezcladas independientemente.

Consulta los archivos listos para probar en [`examples/`](examples/):
- `examples/sample_english.json`
- `examples/sample_english.toml`
- `examples/sample_english.yaml`

También puedes descargar plantillas directamente desde la pantalla inicial de la app.

## Cómo agregar un nuevo tipo de juego

1. Añade una nueva variante en `ExerciseKind` (y sus DTOs de `ClientPayload`, `AnswerSubmission` y `FeedbackDetail`) en `src/models.rs`.
2. Agrega su validación en `src/parser.rs` y su preparación/evaluación en `src/engine.rs`.
3. Registra su renderizador en `GAME_RENDERERS` dentro de `static/app.js`.

## Pruebas

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```
