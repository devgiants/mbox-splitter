# Architecture du CLI séquentiel

Le binaire Rust traite les arguments, valide le fichier ouvert et parcourt les octets avec un lecteur tamponné. La recherche saute jusqu’au prochain LF puis compare les cinq octets du séparateur sans accumuler la ligne. Les positions et compteurs utilisent des entiers sur 64 bits.

Le découpage conserve les positions du groupe courant et du message en cours. Quand un message entier ferait dépasser la limite, le CLI relit la plage du groupe précédent depuis le même fichier, la copie puis reprend le parcours à la position sauvegardée. Ce choix demande une source stable et deux lectures des données pour borner la mémoire indépendamment des volumes.

Si le message dépasse à lui seul la limite, le CLI publie immédiatement sa plage avec le suffixe `_oversized` après avoir publié tout groupe précédent non vide. Le groupe suivant commence à la fin de cette plage. Les deux types de sorties partagent le même index et le même mécanisme de publication.

Chaque sortie transite par un fichier exclusif .partial dans la destination, avec des droits limités au propriétaire sous Unix. Après copie complète et synchronisation, un lien physique publie le nom définitif sans remplacement. Le nom temporaire est ensuite retiré. La destination doit être de confiance et stable pendant le traitement. Sous Linux, le descripteur du répertoire maintenu ouvert via /proc/self/fd limite les risques de redirection du chemin. La dépendance libc fournit les drapeaux Unix d’ouverture, notamment pour éviter le blocage sur une FIFO. Aucun runtime asynchrone n’est nécessaire.

## Recherche des goulots d’étranglement avant F003

Le balayage et la copie partagent le même curseur. À chaque publication, le CLI suspend la détection des séparateurs jusqu’à la fin de la copie, de la synchronisation et de la publication du fichier. Cette dépendance explique pourquoi les étapes se succèdent. Elle ne permet pas de savoir laquelle limite le débit, ni si leur exécution concurrente réduirait la durée totale.

Le [benchmark séquentiel de F002](benchmarks/F002.md) fournit une référence pour examiner cette question avant de spécifier F003. Il fait varier le volume, le nombre de messages et le nombre de sorties pour distinguer trois sources de coût.

| Scénarios | Question étudiée | Observation à interpréter |
|---|---|---|
| B01 et B02 | Que coûte la publication de huit sorties au lieu de quatre pour la même archive de 1 Gio ? | Chaque sortie entraîne une copie, un retour au point de reprise et une synchronisation. Le changement de seuil modifie aussi la taille des copies et active l’isolation des messages. |
| B03 comparé à B01 | À volume voisin, quel travail supplémentaire entraînent quatre millions de petits messages ? | Le temps CPU augmente. Sur un extrait de 10 000 messages, le traçage relève 10 001 consultations de position. Il reste à séparer leur coût de celui de la recherche des LF, de la planification et des publications supplémentaires. |
| B04 | Sur 10 Gio de messages de tailles variées, où le CLI passe-t-il son temps pendant les 274 publications ? | Dans une exécution instrumentée distincte, la copie et la synchronisation dominent les appels tracés. Le stockage virtiofs empêche d’attribuer ces attentes au seul disque physique. |

Le [pilote Rust](../examples/benchmark/linux.rs) exécute le CLI comme un processus externe. Il déduit les sorties attendues des tailles générées, sans utiliser le découpeur. Seul le CLI est chronométré. Le pilote relève la résidence des pages avant chaque passage, puis vérifie le bilan, les noms, les tailles et la reconstruction octet par octet. Cette séparation permet de réutiliser le même contrôle si l’implémentation évolue.

Pour évaluer une piste d’optimisation, comparer sur le même support et à état de cache comparable la médiane et la dispersion du débit, les temps CPU utilisateur et système et le pic mémoire. Une faible occupation CPU peut traduire des attentes de stockage. Des copies simultanées pourraient alors se disputer la même bande passante. Le traçage ciblé des appels système et les mesures sur le stockage hôte permettront de tester cette hypothèse avant de choisir les étapes à exécuter en concurrence.
