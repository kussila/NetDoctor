# NetDoctor

NetDoctor surveille la connexion entre un PC Windows, sa box et Internet. En cas de coupure, le rapport indique quand elle a été observée et si la box répondait encore à ce moment-là.

[Exemple de rapport PDF](docs/exemple.pdf) · [Mesures et limites](docs/mesures.md) · [English](docs/en.md)

![Écran de diagnostic de NetDoctor](docs/accueil.png)

## Utilisation

Dans **Releases**, récupérez le ZIP Windows x64 de la version 0.3.0. Extrayez-le et ouvrez `NetDoctor.exe`. L’application est portable. **Voir un exemple** permet de l’essayer hors ligne, avec des données fictives.

- **Diagnostic** vérifie la connexion immédiatement. Choisissez **Box seule** pour tester uniquement la liaison locale.
- **Surveillance** enregistre un relevé toutes les 10, 30 ou 60 secondes. Vous pouvez réduire la fenêtre. Si vous la fermez, la surveillance s’arrête.
- **Mes rapports** donne accès aux anciens tests et aux PDF. Le résumé tient sur une page. Le rapport complet ajoute les mesures détaillées.

NetDoctor mesure les délais de réponse et les interruptions. Il ne mesure pas le débit en Mbit/s. Les tests Internet utilisent Cloudflare et Google. Un échec sur l’un des deux services ne suffit pas à conclure à une coupure.

Les données restent dans `%LOCALAPPDATA%\NetDoctor`. Les rapports ne sont jamais envoyés automatiquement.

## Compilation

Sous Windows x64, installez [Rust stable](https://rustup.rs/) avec les outils C++ MSVC et le SDK Windows.

```powershell
cargo build --release --locked
.\target\release\netdoctor-gui.exe
```

Après compilation, le second exécutable, `netdoctor.exe`, est la [version en ligne de commande](docs/cli.md). Les deux interfaces partagent le même historique.

## Projet

[Contribuer](CONTRIBUTING.md) · [Versions](CHANGELOG.md) · [Sécurité](SECURITY.md) · [Licence MIT](LICENSE) · [Dépendances](THIRD_PARTY_NOTICES.txt) · [Police DM Sans](assets/OFL.txt)
