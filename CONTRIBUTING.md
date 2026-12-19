# Contribuer

Pour signaler un bug, indiquez la version de Windows, le mode de test et les étapes qui reproduisent le problème. Pour un diagnostic incorrect, précisez ce que faisaient les autres appareils sur le même réseau. Évitez de publier votre historique ou un rapport contenant des données personnelles.

## Code

La fenêtre (`src/desktop/`) et la console (`src/main.rs`, `src/ui.rs`) partagent le même moteur.

- `language.rs` gère le choix de langue. Pour chaque nouveau texte, vérifiez les deux langues.
- `engine.rs` planifie les relevés et les enregistre via `storage.rs`.
- `probes.rs` exécute les tests. Les appels aux API Windows se trouvent dans `platform.rs`.
- `analysis.rs` calcule les statistiques. `summary.rs` interprète les mesures par relevé.
- `report/` génère les fichiers PDF, CSV et JSON.

Pour corriger un diagnostic, ajoutez un cas à [tests/diagnosis.rs](tests/diagnosis.rs). La session fictive de [src/demo.rs](src/demo.rs) contient deux interruptions, une période de lenteur et une pause de mesure.

## Vérifications

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Les tests automatisés utilisent des données fictives ou la boucle locale. Les tests de rendu ne nécessitent pas de bureau graphique. Pour vérifier une modification de l’interface sous Windows, lancez `cargo run --locked --bin netdoctor-gui` et ouvrez **Voir un exemple**.

Après une modification du PDF, régénérez les exemples [français](docs/exemple.pdf) et [anglais](docs/example.pdf) avec `cargo run --locked --example report` et vérifiez les quatre pages.
