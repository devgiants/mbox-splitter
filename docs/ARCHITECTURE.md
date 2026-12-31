# Architecture du CLI MBOX Splitter

## Traitement séquentiel et concurrent (F003)

Le thread principal valide les arguments, ouvre une source régulière et prépare la destination. Il détecte les frontières et décide seul du regroupement. La copie suit le même plan pour toutes les valeurs de `--workers`.

```text
source ouverte → BufReader → détection → planification (index, début, fin)
                                             │
                             ┌───────────────┴────────────────────┐
                             │ N = 1                              │ N > 1
                             │ appel direct                       ↓
                             │                           file de N − 1 plages
                             │                                    ↓
                             │                           N − 1 threads de copie
                             └───────────────┬────────────────────┘
                                             ↓
                     copie bornée → synchronisation → publication
                                             ↓
                             fin de tous les travaux → bilan
```

### Planification et accès à la source

Dans [main.rs](../src/main.rs), le scanner saute jusqu’au prochain LF puis compare les cinq octets de `From ` sans accumuler la ligne. Un compteur u64 additionne les octets sautés et ceux du préfixe effectivement consommés, y compris lors d’une correspondance partielle. Les octets lus par anticipation restent hors du compte. La frontière se situe cinq octets avant la position logique après reconnaissance, ou à la position finale en fin de fichier.

Le planificateur émet le groupe précédent si l’ajout du message ferait dépasser la limite. Il émet séparément chaque message surdimensionné. L’index commun est attribué avant la copie. Le nom et le suffixe dépendent exclusivement de cet index, du préfixe, de la longueur et de la limite.

Le balayage et la copie couvrent chacun tous les octets. La source doit rester stable. Sous Linux, [copy.rs](../src/copy.rs) rouvre le descripteur validé via `/proc/self/fd` pour chaque plage. Ce nouveau curseur peut être repositionné sans déplacer celui du scanner. Un simple clonage du descripteur partagerait sa position. La lecture limitée à la plage conserve la possibilité de transfert noyau via `io::copy`. Si la réouverture échoue, le repli lit à des positions explicites sur le fichier validé. Les autres Unix utilisent `read_at`. Sous Windows, scanner et copies indiquent chacun leur position à `seek_read`.

### Concurrence et arrêt

[pipeline.rs](../src/pipeline.rs) exécute la publication directement avec un seul worker, le réglage par défaut. Pour N de 2 à 16, un canal synchrone contient au plus N − 1 plages en attente. Au plus N − 1 autres sont traitées. Le scanner attend quand la file est pleine. Le verrou du récepteur est relâché avant toute copie. La mémoire et les descripteurs ouverts dépendent ainsi de N et des tampons, indépendamment du nombre de messages ou de sorties.

Sur erreur de publication ou panique interceptée, un indicateur partagé signale l’arrêt. Le producteur vérifie cet indicateur à la soumission et chaque consommateur avant de commencer une publication. L’abandon du dernier récepteur réveille un producteur bloqué. La fin de la planification ferme le canal, et une erreur du planificateur signale aussi l’arrêt. Les copies déjà engagées peuvent se terminer. Le CLI attend les threads avant le bilan ou le diagnostic. Les sorties publiées restent disponibles et peuvent avoir des index discontinus après une erreur.

### Publication

Chaque sortie transite par un fichier exclusif .partial dans la destination, avec des droits limités au propriétaire sous Unix. Après copie complète et synchronisation, un lien physique publie le nom définitif sans remplacement. Le nom temporaire est ensuite retiré. La destination doit être de confiance et stable pendant le traitement. Sous Linux, le descripteur du répertoire maintenu ouvert via /proc/self/fd limite les risques de redirection du chemin. La dépendance libc fournit les drapeaux Unix d’ouverture, notamment pour éviter le blocage sur une FIFO. Aucun runtime asynchrone n’est nécessaire.

## Recherche des goulots d’étranglement avant F003

Dans la référence F002, le balayage et la copie partagent le même curseur. À chaque publication, le CLI suspend la détection des séparateurs jusqu’à la fin de la copie, de la synchronisation et de la publication du fichier. Cette dépendance explique pourquoi les étapes se succèdent. Elle ne permet pas de savoir laquelle limite le débit, ni si leur exécution concurrente réduirait la durée totale.

Le [benchmark séquentiel de F002](benchmarks/F002.md) fournit une référence pour examiner cette question avant de spécifier F003. Il fait varier le volume, le nombre de messages et le nombre de sorties pour distinguer trois sources de coût.

| Scénarios | Question étudiée | Observation à interpréter |
|---|---|---|
| B01 et B02 | Que coûte la publication de huit sorties au lieu de quatre pour la même archive de 1 Gio ? | Chaque sortie entraîne une copie, un retour au point de reprise et une synchronisation. Le changement de seuil modifie aussi la taille des copies et active l’isolation des messages. |
| B03 comparé à B01 | À volume voisin, quel travail supplémentaire entraînent quatre millions de petits messages ? | Le temps CPU augmente. Sur un extrait de 10 000 messages, le traçage relève 10 001 consultations de position. Il reste à séparer leur coût de celui de la recherche des LF, de la planification et des publications supplémentaires. |
| B04 | Sur 10 Gio de messages de tailles variées, où le CLI passe-t-il son temps pendant les 274 publications ? | Dans une exécution instrumentée distincte, la copie et la synchronisation dominent les appels tracés. Le stockage virtiofs empêche d’attribuer ces attentes au seul disque physique. |

Le [pilote Rust](../examples/benchmark/linux.rs) exécute le CLI comme un processus externe. Il déduit les sorties attendues des tailles générées, sans utiliser le découpeur. Seul le CLI est chronométré. Le pilote relève la résidence des pages avant chaque passage, puis vérifie le bilan, les noms, les tailles et la reconstruction octet par octet. Cette séparation permet de réutiliser le même contrôle si l’implémentation évolue.

Pour évaluer une piste d’optimisation, comparer sur le même support et à état de cache comparable la médiane et la dispersion du débit, les temps CPU utilisateur et système et le pic mémoire. Une faible occupation CPU peut traduire des attentes de stockage. Des copies simultanées pourraient alors se disputer la même bande passante. Le traçage ciblé des appels système et les mesures sur le stockage hôte permettront de tester cette hypothèse avant de choisir les étapes à exécuter en concurrence.

La [campagne F003](benchmarks/F003.md) sépare l’effet du compteur logique, celui des accès indépendants et celui de la concurrence. Sur B04, deux threads suffisent à franchir le seuil approuvé dans la VM. L’écart entre huit et seize threads reste dans la dispersion observée.

## Suivi de progression (F004)

Le CLI lit la taille sur le descripteur déjà validé. Après validation du premier séparateur et préparation de la destination, il encadre l’exécution du pipeline par le suivi. Avec `--no-progress`, le pipeline reçoit directement une absence de compteurs.

Le scanner transmet sa position logique et le nombre de messages délimités tous les 4 096 messages, avant soumission d’une sortie et en fin d’analyse. Après publication et nettoyage réussis, chaque copieur ajoute la longueur de sa plage et incrémente le nombre de fichiers. Le verrou protège uniquement la mise à jour ou la copie de quatre entiers. Aucun formatage ni accès au terminal ne se fait sous ce verrou.

Le thread de restitution prend un instantané, calcule le débit et l’ETA sur une horloge monotone puis attend au maximum 500 ms sur un canal. Le retour du pipeline après jonction des copieurs déclenche la restitution finale et réveille le thread sans attendre la prochaine échéance. Le thread principal l’attend avant tout avertissement ou diagnostic. Le suivi peut s’interrompre seul si stderr devient indisponible.

La largeur initiale du terminal Unix détermine le rendu. Le tableau utilise deux barres, s’empile en dessous de 73 colonnes et respecte `NO_COLOR`. Sans terminal utilisable (dont moins de 32 colonnes ou 14 lignes), la restitution est textuelle. Le nom de base affiché est limité à l’ASCII imprimable, les autres caractères sont remplacés par des points d’interrogation.
