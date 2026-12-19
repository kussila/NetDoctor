# NetDoctor

**Français** · [English](README.en.md)

Quand Internet coupe, est-ce que votre box répond encore ? NetDoctor teste la connexion entre votre PC, votre box et Internet. Le rapport indique **à quelle heure le problème est apparu**, où il se situe probablement et quoi vérifier ensuite.

[Voir un exemple de rapport](docs/exemple.pdf) · [Versions Windows x64](https://github.com/kussila/NetDoctor/releases) · [Comprendre les mesures](docs/mesures.md)

![Accueil de NetDoctor avec les quatre modes de diagnostic et le choix de la langue](docs/accueil.png)

## Premier essai

1. Téléchargez le ZIP qui se termine par `windows-x64.zip` dans [Releases](https://github.com/kussila/NetDoctor/releases). Extrayez tout le dossier et ouvrez `NetDoctor.exe`. L’application fonctionne sans installation.
2. Dans la barre de gauche, choisissez **Français** ou **English**. NetDoctor mémorise votre choix sur ce PC.
3. Cliquez sur **Voir un exemple** pour lire un bilan fictif hors ligne, ou sur **Lancer le diagnostic** pour tester votre connexion.

Le choix de langue est disponible à partir de la version de développement `0.4.0-dev.1`. La version `0.3.0` s’ouvre uniquement en français.

## Quel test choisir ?

| Votre problème | Par où commencer |
| --- | --- |
| Internet vient de couper | Dans **Diagnostic**, lancez le test **Rapide** pour vérifier la box et Internet. |
| Vous soupçonnez le Wi-Fi | Choisissez **Box seule**. Si possible, comparez avec un essai par câble Ethernet. |
| La connexion ralentit ou coupe par moments | Dans **Surveillance**, commencez par 30 minutes avec un relevé toutes les 10 secondes. Gardez le PC éveillé. Vous pouvez réduire la fenêtre. La fermer arrête la surveillance. |
| Certains sites mettent du temps à s’ouvrir | Choisissez **Noms des sites** pour comparer les réponses DNS. |

## Lire et partager le rapport

Dans **Mes rapports**, ouvrez un test par sa date. Le **résumé PDF** tient sur une page. Il indique les incidents observés, les vérifications à faire et, si nécessaire, un message à transmettre à votre opérateur. Le **rapport complet** ajoute le journal, les graphiques et les résultats techniques sur trois pages.

Pour obtenir le même bilan en anglais, sélectionnez **English** et exportez à nouveau le PDF. Cela fonctionne aussi avec les anciens tests. Les PDF déjà créés restent inchangés.

## Mesures et confidentialité

NetDoctor mesure les temps de réponse et repère les interruptions et les ralentissements. Le débit en Mbit/s reste à mesurer séparément. Les tests Internet utilisent Cloudflare et Google. Un seul service inaccessible ne suffit pas à conclure à une coupure. [Comment interpréter les résultats](docs/mesures.md)

L’historique et les préférences restent sur votre PC dans `%LOCALAPPDATA%\NetDoctor`. Les services testés voient l’adresse IP de votre connexion. Vous décidez à qui envoyer un rapport.

## Compiler sous Windows x64

Installez [Rust stable](https://rustup.rs/), les outils de compilation C++ MSVC et le SDK Windows. Dans PowerShell, depuis la racine du dépôt, exécutez les commandes suivantes.

```powershell
cargo build --release --locked
.\target\release\netdoctor-gui.exe
```

La [version en ligne de commande](docs/cli.md) partage le même historique. Pour créer un exemple en anglais, lancez `.\target\release\netdoctor.exe --lang en demo --out example.pdf`.

## Projet

[Contribuer](CONTRIBUTING.md) · [Versions](CHANGELOG.md) · [Sécurité](SECURITY.md) · [Licence MIT](LICENSE) · [Dépendances](THIRD_PARTY_NOTICES.txt) · [Police DM Sans](assets/OFL.txt)
