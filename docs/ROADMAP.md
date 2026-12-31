# MBOX Splitter — Roadmap fonctionnelle

- Version initiale : 0.1.0
- Vision : [VISION.md](VISION.md)

## Incréments

| ID | Fonctionnalité | Dépendances | Statut |
| --- | --- | --- | --- |
| F001 | Découpage séquentiel fiable | Aucune | [Livrée le 31 décembre 2026](features/F001.md) |
| F002 | Gestion des emails surdimensionnés | F001 | [Livrée le 31 décembre 2026](features/F002.md) |
| F003 | Traitement concurrent | F001, F002 | Planifiée |
| F004 | Suivi de progression | F001 ; après F003 de préférence | Facultative |

## F001 — Découpage séquentiel fiable

**Bénéfice :** disposer d'un CLI immédiatement utilisable, constituant une référence fiable pour les évolutions et les mesures de performance.

Périmètre :
- Sélection d'un fichier source et d'un répertoire de destination.
- Configuration de la taille maximale et du préfixe des fichiers générés.
- Découpage en fichiers MBOX ordonnés respectant la limite, sans scinder les messages ni modifier leurs octets.
- Traitement séquentiel à mémoire bornée, adapté aux gros volumes dès ce premier incrément.
- Signalement des erreurs, protection de la source et des fichiers existants, bilan simple du traitement.

Dans F001, les messages dépassant individuellement la taille maximale provoquaient une erreur explicite. Depuis F002, le CLI les isole automatiquement. La concurrence et la progression détaillée sont exclues.

**Jalon :** premier CLI utilisable sur les archives supportées dont chaque message respecte la limite.

## F002 — Gestion des emails surdimensionnés

**Bénéfice :** traiter une archive complète même si certains messages excèdent la taille maximale autorisée.

Périmètre :
- Isolation de chaque message surdimensionné dans un fichier dédié.
- Poursuite du traitement des autres messages.
- Identification des fichiers exceptionnels et maintien d'un ordre de reconstruction déterministe.
- Préservation des garanties de F001.

**Jalon :** parité fonctionnelle avec le périmètre du CLI PHP historique, sans obligation de reproduire son interface ou ses défauts.

## F003 — Traitement concurrent

**Bénéfice :** améliorer le débit de traitement des archives volumineuses.

Périmètre :
- Mesure reproductible des performances de l'implémentation séquentielle.
- Introduction d'un traitement concurrent avec un nombre de workers configurable.
- Résultats déterministes et identiques à la référence séquentielle, y compris pour les messages surdimensionnés.
- Maîtrise des ressources et propagation correcte des erreurs.
- Comparaison mesurée des performances et de la consommation mémoire avec la référence.

Les mesures orientent le choix du modèle de concurrence. Aucun runtime, framework, nombre de threads par défaut ou facteur d'accélération n'est imposé. La qualification devra établir un bénéfice sur une charge cible représentative ; si le stockage limite le gain, réexaminer l'approche avant livraison.

**Jalon :** version cible concurrente, qualifiée sur l'intégrité, les ressources et les performances.

## F004 — Suivi de progression (facultative)

**Bénéfice :** rendre observable une opération potentiellement longue.

Périmètre :
- Indication de l'avancement en octets traités.
- Informations utiles sur le débit et les fichiers générés.
- Estimation du temps restant si suffisamment fiable.

Le bilan final simple est déjà inclus dans F001. F004 reste optionnelle et sa priorité pourra évoluer selon les retours d'usage.

## Pilotage incrémental

Chaque fonctionnalité suit le skill `$sdd`. Ses règles métier détaillées, critères d'acceptation, décisions et résultats sont établis dans son document de suivi au moment de la spécification, puis qualifiés et approuvés avant développement.

La lecture des buffers, la détection des séparateurs, les calculs de plages d'octets et l'écriture des fichiers constituent des responsabilités techniques, pas des fonctionnalités autonomes. Elles émergent au fil des incréments via ATDD/TDD.

L'architecture réelle est documentée lorsque les décisions correspondantes sont prises. La roadmap évolue selon les acquis, les mesures et les décisions humaines, après chaque livraison. Aucun statut « livré » ne peut être déduit de cette roadmap initiale.
