# Comment lire un diagnostic

[NetDoctor en français](../README.md) · [English](en.md) · [Exemple de rapport](exemple.pdf)

Pendant une surveillance, le plus utile est de comparer les réponses de la box et des deux services Internet **au même moment**.

| Observation | Vérification à faire |
| --- | --- |
| La box répond d’habitude, puis cesse de répondre en même temps que les deux services | Refaites le test avec un câble ou depuis un autre appareil relié à la box. |
| La box continue de répondre, les deux services deviennent injoignables | Vérifiez si un deuxième appareil sur le même réseau rencontre le problème. Si oui, notez les horaires pour l’opérateur. |
| Seul un service répond lentement | Comparez avec les autres sites utilisés au même moment. Le retard peut être propre au service ou au trajet suivi. |
| Les connexions directes fonctionnent, mais les sites tardent à s’ouvrir | Dans **Diagnostic**, choisissez **Noms des sites** pour comparer les réponses DNS. |
| La box ne répond jamais au ping, même quand Internet fonctionne | La box peut filtrer les échos ICMP. Le test local reste alors indéterminé. |

## Ce que montre le graphique

En surveillance, la courbe **Box** donne le temps aller-retour d’un ping ICMP. Les courbes **Cloudflare** et **Google** donnent le temps nécessaire pour établir une connexion TCP sur le port 443 en IPv4. Les pings vers les deux services figurent aussi dans le tableau de la dernière page du PDF complet.

NetDoctor utilise [Cloudflare](https://developers.cloudflare.com/1.1.1.1/ip-addresses/) et [Google Public DNS](https://developers.google.com/speed/public-dns/docs/using). Les [adresses](../config/endpoints/dns.toml) sont intégrées à la compilation. Le routage anycast peut faire varier le serveur joint. Ces mesures ne permettent pas de comparer le trafic national au trafic international.

## Quand NetDoctor compte un incident

- **Interruption** — Les deux connexions TCP échouent ensemble pendant au moins deux relevés consécutifs. La reprise correspond au premier relevé où au moins une connexion aboutit.
- **Ralentissement** — Les deux connexions aboutissent mais atteignent le seuil de lenteur pendant au moins deux relevés consécutifs. Le seuil par défaut est de 150 ms.
- **Pause de mesure** — Le temps entre deux relevés dépasse 1,5 fois l’intervalle prévu ou l’horloge recule. Le logiciel sépare alors les observations.

Avec un relevé toutes les 30 secondes, deux échecs à 18 h 00 et 18 h 00 min 30 s suivis d’une réponse à 18 h 01 donnent une durée estimée d’une minute. L’heure réelle de la coupure et celle du rétablissement peuvent tomber entre les contrôles. Une coupure plus courte que l’intervalle peut passer inaperçue.

Si la session se termine avant le rétablissement, la durée finale reste inconnue. Un incident concerne les services testés. Il ne suffit pas à attribuer la panne à l’opérateur.

## Tableau technique

Les statistiques sont calculées séparément pour chaque cible et chaque protocole.

- Le taux d’échec exclut les essais indisponibles. Un échec TCP ou DNS ne correspond pas nécessairement à une perte de paquet.
- La moyenne et la médiane portent sur les réponses reçues. Le 95e percentile apparaît à partir de 20 réponses valides.
- La gigue est la moyenne des écarts absolus entre deux délais successifs. Le calcul ne relie pas les mesures séparées par un échec ou une pause.
- Le taux de réponse TCP compte les relevés où au moins une des deux connexions aboutit, parmi ceux où les deux sont exploitables.

Le diagnostic approfondi teste aussi IPv6 et la résolution de `example.com.` via le système, DNS sur UDP et DNS sur HTTPS. Le cache peut raccourcir le temps de réponse du système.

## Données enregistrées

Chaque relevé terminé est enregistré dans `history.sqlite3`. Le PDF reprend l’heure locale au début de la session. Les données brutes sont en UTC. Pour examiner tous les relevés d’une longue session, utilisez les [exports CSV ou JSON](cli.md).

Les services interrogés voient l’adresse source de la connexion. La base reste sur le PC et l’application ne la chiffre pas. Si vous renseignez l’opérateur ou l’offre dans les réglages, ces champs figurent dans les exports PDF et JSON. Relisez-les avant de partager un fichier.
