# F001 à F003 — Tests d’acceptation, qualification et essais manuels

## Tests d’acceptation en Rust

Depuis la racine du dépôt, Cargo compile et lance le véritable CLI.
Chaque test de [acceptance.rs](acceptance.rs) porte le numéro du
critère métier de [F001](../docs/features/F001.md), [F002](../docs/features/F002.md) ou [F003](../docs/features/F003.md) qu’il illustre. Les scénarios
définissent les messages d’entrée, les options et les résultats attendus.
Les regroupements sont explicites, sans recalcul du découpage attendu.
Le pilote dans [common/cli.rs](common/cli.rs) vérifie aussi la conservation
de la source et la confidentialité des diagnostics à chaque invocation.

```sh
cargo test --locked
cargo test --test acceptance ac_003
cargo test --test acceptance ac_011
```

Sous Linux, les 26 scénarios d’acceptation rapides incluent les vérifications Unix
des permissions, liens, FIFO et erreurs d’écriture. Chaque scénario utilise
un répertoire temporaire indépendant. Python n’est pas requis.

## Qualification mémoire AC-012 et AC-022 sous Linux

[qualification.rs](qualification.rs) est exclu de la suite rapide.
Prévoir plus de 2 Gio libres dans le répertoire temporaire.

```sh
cargo test --release --test qualification -- --ignored --nocapture --test-threads=1
```

AC-022 reprend huit messages de 128 Mio avec une limite de 64 Mio et vérifie huit fichiers isolés.

AC-012 génère successivement huit messages de 128 Mio sur une ligne chacun
puis quatre millions de messages de 64 octets. Il contrôle les tailles, le
nombre de fichiers et la reconstruction octet par octet. Le pic RSS du CLI
mesuré par `wait4` doit rester inférieur ou égal à 65 536 Kio pour chaque
charge. Les volumes du générateur manuel ci-dessous sont indépendants.

## Fixtures manuelles

Ces fichiers synthétiques ciblent la convention F001 (séparateur `From ` en
début de ligne). Les tailles incluent tous les octets du message, séparateur
compris.

Les sept archives de `tests/fixtures/` sont prêtes à utiliser après clonage.
Git les traite comme des fichiers binaires pour préserver les fins de ligne et
les octets non UTF-8. Les exemples ci-dessous utilisent Bash sous GNU/Linux.
Exécuter les commandes depuis la racine du dépôt dans le même terminal.

## Tests rapides

```bash
cargo build --release
CLI=target/release/mbox-splitter
```

| Fixture (dans tests/fixtures/) | --max-size (octets) | Résultat attendu |
|---|---:|---|
| single.mbox | 4000 | 1 fichier de 1024 octets |
| nominal.mbox | 4000 | 2 fichiers de 3500 octets, 4 messages |
| exact-limit.mbox | 4000 | 2 fichiers de 4000 et 1000 octets |
| tricky.mbox | 2048 | 2 fichiers de 2048 et 1024 octets, 3 messages |
| empty.mbox | 4000 | Succès, aucun fichier |
| invalid.mbox | 4000 | Échec, aucun résultat valide |
| oversized.mbox | 4000 | Deux fichiers standards de 4000 et 1000 octets, puis `temp_mbox_2_oversized.mbox` de 5000 octets avec avertissement |

Exemple (répertoire de destination neuf) :

```bash
"$CLI" tests/fixtures/nominal.mbox target/manual-output/nominal --max-size 4000
wc -c target/manual-output/nominal/*.mbox
cat target/manual-output/nominal/temp_mbox_{0,1}.mbox | cmp - tests/fixtures/nominal.mbox
grep -ac '^From ' target/manual-output/nominal/*.mbox
```

`cmp` ne doit afficher aucune différence et doit retourner 0.

Relancer la même commande sur le même répertoire : elle doit échouer sans
écraser les résultats existants. Vérifier également l'échec avec
`--max-size 0` et avec `--prefix '../escape_'`.

Pour une archive comportant un grand nombre de sorties, reconstruire en ordre
numérique (GNU/Linux, Bash) :

```bash
set -o pipefail
find target/manual-output/nominal -maxdepth 1 -type f -name 'temp_mbox_*.mbox' -print0 \
  | sort -zV | xargs -0 -r cat | cmp - tests/fixtures/nominal.mbox
```

## Générateur Rust autonome

Cargo détecte [le générateur](../examples/generate_fixtures.rs) comme exemple.
Il utilise uniquement la bibliothèque standard Rust.
Les fichiers prédéfinis sont créés par défaut sous `target/manual-fixtures/`,
hors du suivi Git. Sans option, le générateur exécute `--small`.
Le générateur refuse d'écraser un fichier existant : utiliser une destination
neuve pour répéter une génération.

```bash
cargo run --release --example generate_fixtures -- --help
cargo run --release --example generate_fixtures -- --small
```

Le mode personnalisé requiert les trois options ci-dessous et exclut
`--directory`, `--small`, `--large` et `--many`. La taille de chaque message
inclut le séparateur et les en-têtes. Cet exemple écrit 1 024 000 000 octets.

```bash
cargo run --release --example generate_fixtures -- \
    --messages 100000 --message-size 10240 \
    --output target/manual-fixtures/custom.mbox
```

Pour contrôler la reproductibilité des sept fichiers après une modification
du générateur, utiliser un répertoire temporaire neuf. Une comparaison réussie
ne produit aucune sortie et renvoie le code 0.

```bash
fixtures=$(mktemp -d)
cargo run --release --example generate_fixtures -- --small --directory "$fixtures"
diff -qr tests/fixtures "$fixtures"
```

## Tests volumétriques (génération locale)

Les archives volumineuses restent sous `target/`, ignoré par Git.
Les commandes de mesure nécessitent GNU time (paquet `time`).
Pour vérifier uniquement le découpage, omettre `/usr/bin/time -v`.
Utiliser des destinations neuves et prévoir l’espace pour les sorties
en plus des archives générées.

```bash
cargo run --release --example generate_fixtures -- --large
/usr/bin/time -v "$CLI" target/manual-fixtures/large.mbox \
    target/manual-output/large --max-size 268435456
```

Attendu : 8 messages de 128 Mio, 4 fichiers de 256 Mio, RSS maximal du CLI
inférieur ou égal à 65 536 Kio. Chaque message contient une ligne très longue.
Prévoir plus de 2 Gio d'espace disponible pour l'entrée et les sorties.

```bash
cargo run --release --example generate_fixtures -- --many
/usr/bin/time -v "$CLI" target/manual-fixtures/many.mbox \
    target/manual-output/many --max-size 268435456
```

Attendu : 4 000 000 de messages de 256 octets, 4 fichiers (3 de 268435456
octets, puis 218693632 octets), RSS maximal inférieur ou égal à 65 536 Kio.
Prévoir environ 2 Gio d'espace supplémentaire. Vérifier l'intégrité de la
reconstruction dans l'ordre numérique.

Ces fixtures servent à la validation manuelle de F001 et F002. Elles ne constituent
pas une preuve de compatibilité Google Takeout ni un remplacement de la
qualification ATDD/TDD.

## Benchmark séquentiel F002

Le [protocole et les commandes](../docs/benchmarks/F002.md#3-commandes-exécutées)
décrivent les quatre scénarios et les contrôles du pilote Rust sous Linux.
Prévoir plus de 20 Gio libres et GNU time. Les tests rapides du pilote
se lancent avec `cargo test --locked --example benchmark`.

## Qualification F003

Les tests du binaire contrôlent notamment le chevauchement avec des copies
retenues par des canaux et l’arrêt en cas de file pleine. Deux scénarios
Linux supplémentaires utilisent strace pour observer les consultations de
position et les repositionnements du descripteur de balayage.

```sh
cargo test --locked
cargo test --locked --test acceptance -- --include-ignored
cargo test --locked --example benchmark
```

Le pilote accepte un chemin de CLI puis, facultativement, le nombre de
workers. Avec les binaires compilés en release et le répertoire Cargo par
défaut, la commande suivante lance les quatre charges à quatre workers.

```sh
cargo build --locked --release --bins --examples
session=$(mktemp -d target/bench.XXXXXXXX)
target/release/examples/benchmark "$session/P4" target/release/mbox-splitter 4 > "$session/log"
```

Omettre le dernier argument pour mesurer les versions séquentielles S0 et
S1 antérieures à l’option. Chaque appel exige une destination neuve.

## Progression F004

`cargo test --locked --test progress` vérifie le CLI, notamment avec un pseudo-terminal Linux, un nom de source hostile et un canal saturé. Le test unitaire AC-035/036 retient la première publication par canal et fixe la durée à deux secondes pour vérifier les valeurs intermédiaires.

La [qualification F004](../docs/benchmarks/F004.md) décrit les deux binaires à préparer. Hors chronométrage, lancer sous Linux avec Python 3 et strace récent :

```sh
python3 tests/progress_trace.py target/F004/base target/F004/candidate
```

Le contrôle compare les threads et les appels système, retient la première synchronisation pendant trois périodes de restitution, puis injecte une erreur de lecture dans le scanner. Les traces portent uniquement sur les données synthétiques du test.
