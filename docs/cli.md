# Ligne de commande

[English](cli.en.md) · [Retour à NetDoctor](../README.md)

Dans PowerShell, placez-vous dans le dossier `console` du ZIP Windows ou dans `target\release` après compilation. Sans argument, `.\netdoctor.exe` ouvre le menu interactif.

La console reprend la langue choisie dans la fenêtre. Ajoutez `--lang fr` ou `--lang en` pour changer la langue de la commande en cours et de son PDF. Le choix mémorisé reste inchangé. Les valeurs brutes des sessions en CSV et JSON conservent leurs libellés d’origine.

## Faire un test

```powershell
.\netdoctor.exe check
.\netdoctor.exe check --local
.\netdoctor.exe check --full
.\netdoctor.exe monitor --duration 1h --interval 30s
```

`--local` limite le test à la box. `--full` ajoute des contrôles DNS, IPv6 et HTTPS à chaque relevé. La surveillance reste au premier plan. **Ctrl+C** l’arrête et conserve les relevés terminés.

Les commandes `dns`, `ping --count 5` et `trace` permettent de tester séparément la résolution de noms, le ping et le trajet vers Google Public DNS. Utilisez `--help` après une commande pour voir ses options.

## Retrouver un incident

```powershell
.\netdoctor.exe history --last 7d
.\netdoctor.exe history --session 4
.\netdoctor.exe report --session 4 --summary --out resume.pdf
.\netdoctor.exe report --session 4 --pdf --out rapport.pdf
.\netdoctor.exe report --session 4 --csv --out mesures.csv
.\netdoctor.exe report --session 4 --json --out session.json
```

Remplacez `4` par le numéro affiché dans votre historique. Sans `--session`, la commande `report` prend le dernier test avec des mesures. Un fichier existant est conservé. Donnez un autre nom au nouvel export.

Pour générer un exemple sans contacter de service externe ni ajouter de session à la base, utilisez `.\netdoctor.exe demo --out exemple.pdf`.

## Réglages

`.\netdoctor.exe config --init` crée le fichier `config.toml` dans le dossier de données. Les [valeurs par défaut](../config/default.toml) sont relues si le fichier est absent. Les changements s’appliquent au prochain test.

Le dossier par défaut est `%LOCALAPPDATA%\NetDoctor`. La variable `NETDOCTOR_DATA_DIR` s’applique aux deux interfaces. L’option `--data-dir` permet à la console d’ouvrir ponctuellement une autre base.

Par défaut, NetDoctor conserve toutes les sessions. Si `retention_days` est positif, le prochain test efface les sessions closes dont la date de début dépasse cette ancienneté. Les fichiers exportés restent sur le disque.
