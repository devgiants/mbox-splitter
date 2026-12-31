# MBOX Splitter — Vision produit

- Version : 0.1.0
- Référence : [mbox-splitter (CLI PHP)](https://github.com/devgiants/mbox-splitter)

## Problématique

Les exports de messagerie au format MBOX peuvent atteindre plusieurs dizaines ou centaines de gigaoctets. Leur taille empêche parfois leur import direct dans un outil de messagerie imposant une limite par fichier.

Le CLI PHP existant permet de découper ces exports. La refonte Rust vise à fiabiliser ce traitement et à améliorer ses performances, sans reproduire les défauts de l'implémentation historique.

## Objectif

Fournir un CLI local, simple et performant, capable de découper un fichier MBOX volumineux en plusieurs fichiers MBOX de taille maîtrisée, sans altérer leur contenu ni leur ordre.

Le produit cible les utilisateurs et administrateurs devant réimporter ou transférer des archives de messagerie, notamment des exports Google Takeout.

## Périmètre cible

- Découpage d'un fichier source vers un répertoire de destination.
- Taille maximale configurable des fichiers de sortie et personnalisation de leur préfixe.
- Conservation de messages entiers, sans fragmentation.
- Isolation des messages dépassant individuellement la limite de taille.
- Exploitation de la concurrence lorsqu'elle apporte un gain mesurable.
- Bilan de traitement et signalement explicite des erreurs.

## Garanties essentielles

- Le fichier source reste intact et aucun fichier préexistant n'est écrasé.
- Pour toute exécution réussie sur un MBOX supporté, les messages sont conservés sans perte, duplication, réordonnancement ni modification d'octets. La concaténation des sorties dans l'ordre défini restitue exactement le fichier source.
- Les fichiers ordinaires respectent la taille maximale. Les messages surdimensionnés sont identifiés et isolés dans la version cible.
- La consommation mémoire de travail reste bornée, indépendamment de la taille de l'archive et de ses messages, y compris en mode concurrent.
- Les échecs sont explicites : un traitement partiel ne doit pas être présenté comme réussi.
- Les contenus de messagerie restent locaux et ne sont pas exposés inutilement dans les journaux.

## Principes de conception

- Rust ; traitement des contenus sous forme d'octets, sans supposer un encodage texte.
- Intégrité et déterminisme avant optimisation.
- Une implémentation séquentielle de référence, puis une évolution concurrente fondée sur des mesures reproductibles.
- Clean Architecture pragmatique : responsabilités distinctes, abstractions introduites lorsque leur bénéfice est établi.
- Architecture émergente et dépendances justifiées par les besoins réels.
- Développement incrémental régi par les skills SDD : spécification, revue indépendante, approbation humaine, ATDD/TDD, qualification et livraison.

## Hors périmètre initial

- Analyse MIME, extraction de pièces jointes ou modification des messages.
- Import direct dans un serveur de messagerie.
- Interface graphique, service réseau ou traitement distribué.
- Compatibilité universelle avec toutes les variantes MBOX : les conventions effectivement supportées seront précisées dans les spécifications, à partir de fichiers représentatifs.

## Critères de réussite du produit

Un utilisateur peut découper puis exploiter une archive MBOX de grande taille sans perte de données, avec une empreinte mémoire maîtrisée. Le gain éventuel de la concurrence est établi sur une charge et un environnement de référence ; aucun facteur d'accélération arbitraire n'est imposé a priori.

La roadmap définit les incréments de livraison. Les choix d'algorithme, de dépendances, de modèle de concurrence et d'architecture détaillée relèvent des fonctionnalités concernées.
