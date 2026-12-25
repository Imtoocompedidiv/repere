# Repère

[Ouvrir la page](https://imtoocompedidiv.github.io/repere/) · [English](README.md)

Recherche plein texte dans tous les codes français en vigueur : 165 483 articles de 76 codes, du Code civil au Code du travail. Aucun serveur ne reçoit la question. L'index est un ensemble de fichiers statiques sur GitHub Pages, et la page lit les quelques plages d'octets utiles à chaque recherche, 37 ko pour la recherche médiane sur un index de 72 Mo.

[![Résultats de « autorité parentale séparation des parents », avec l'article 373-2-2 du Code civil ouvert](docs/search.fr.png)](https://imtoocompedidiv.github.io/repere/#q=autorit%C3%A9+parentale+s%C3%A9paration+des+parents)

La bande sous le champ de recherche est la loi elle-même, tous les codes côte à côte. Chaque barre représente 128 articles, et sa hauteur le meilleur score que l'un d'eux pourrait avoir. Les barres jaunes ont été lues pour répondre, les bleues écartées sans l'être. Ici, 3 924 entrées des listes ont été lues sur 24 773, et les dix résultats sont exactement ceux que donnerait la lecture de toutes.

Un article s'ouvre avec sa place dans son code, ses voisins, les articles qu'il cite et ceux qui le citent. Les passages retenus vont dans une note avec leur référence, la date de leur version et leur lien vers Légifrance, et la note s'exporte en Markdown.

![Une note à côté de l'article qu'elle cite, et ce que la recherche a coûté](docs/note.fr.png)

Sur un téléphone, les résultats et l'article se succèdent.

<img src="docs/phone-results.png" width="300" alt="Les résultats sur un téléphone"> <img src="docs/phone-article.png" width="300" alt="L'article sur un téléphone">

Le même moteur indexe aussi vos propres fichiers texte ou Markdown, dans la page. Ils restent dans le navigateur.

## Fonctionnement

**La loi.** La DILA, qui édite Légifrance, publie sa base LEGI sous la forme d'une archive de 1,2 Go et d'une petite archive chaque soir. Un workflow applique les nouvelles chaque nuit, garde les articles en vigueur ce jour-là et construit l'index. Aucune de ces données n'est dans le dépôt.

**Un index lu à distance.** Sur un réseau, une réponse se paie en octets et en allers-retours. Le moteur ne télécharge jamais rien : une question rend sa réponse, ou la liste des plages d'octets qui manquent. La page les demande ensemble, les lui remet et repose la question. Une recherche prend en général quatre allers-retours : le dictionnaire, les en-têtes des listes, les blocs qui comptent, les articles à montrer. Le même code Rust tourne dans les tests, en ligne de commande et dans la page, où il n'a aucune dépendance et pèse 113 ko une fois compressé.

**Ne lire que ce qui peut compter.** Le score est BM25F [1], avec un petit avantage aux articles que d'autres citent [2]. Il est calculé à la construction de l'index et rangé sous la forme d'un entier de 1 à 31, si bien qu'une recherche n'additionne que des entiers. Les listes sont coupées en blocs, et l'en-tête de chacune donne le meilleur niveau de chaque bloc, comme dans les index à maxima par blocs [3]. Le moteur sait donc d'après les en-têtes quels blocs ne peuvent pas changer les dix premiers résultats, et ne les demande pas. Le parcours habituel de ces index avance un curseur d'un document au suivant et décide à chaque pas de ce qu'il faut lire, ce qui coûte à chaque fois un aller-retour sur un réseau. Celui-ci travaille sur toutes les fenêtres à la fois, dans l'esprit de [4], et demande les blocs en quelques lots de plus en plus gros.

**Des textes en petites pages.** Les résultats montrent des extraits : il faut pouvoir décoder les textes par kilo-octet, et les compresseurs généraux s'en sortent mal sur si peu. Le modèle employé ici prédit chaque bit d'après plusieurs contextes, mélangés par un petit réseau qui apprend au fil du texte, comme dans PAQ [5]. Il part de 64 ko de loi choisis pour ce que le reste en répète. Il calcule sur des entiers, car la page doit retrouver exactement ce qu'une autre machine a calculé.

**Ce qui a été tapé.** Les accents sont facultatifs. Un numéro d'article est trouvé quelle que soit son écriture (`L. 121-1`, `l121-1`, `1240 code civil`). Les guillemets cherchent une expression et `-` écarte un mot. Le dernier mot peut être inachevé. Un mot qu'aucun code ne contient est cherché avec une ou deux fautes, par un automate qui longe le dictionnaire trié et saute les pages où rien ne peut correspondre, d'après Schulz et Mihov [6] ; la page dit alors ce qu'elle a cherché à la place.

**Les liens.** La base ne donne les citations que de certains articles, sans leur place dans le texte. Les liens sont trouvés en lisant les textes : `articles L. 121-1 à L. 121-3 et L. 122-1 du code de commerce`, `du même code`, `au présent article`.

Les règles exactes et le format, octet par octet, sont dans [docs/spec.md](docs/spec.md) (en anglais).

## Vérifications

Un second programme, [proof/naive.py](proof/naive.py), suit les mêmes règles sans aucune finesse : il garde tout en mémoire, note chaque article pour chaque recherche et emprunte sa racinisation au projet Snowball. Les deux doivent s'accorder sur chaque article et chaque score.

| Quoi | Résultat | Comment |
| --- | --- | --- |
| Toutes les listes de l'index, articles et niveaux | 167 815 termes, 11 164 354 entrées, aucun écart | `naive.py lists` |
| Des recherches au hasard dans tous les codes : questions, mots, expressions, exclusions, mots inachevés ou mal écrits | 1 600 réponses, aucun écart | `naive.py check` |
| Les textes, intitulés, dates et liens relus dans l'index | les 165 483 articles sont ceux qui y sont entrés | `repere index`, qui sinon n'écrit rien |
| La racinisation, sur la liste de mots du projet Snowball | 21 653 racines, aucun écart | `cargo test` |
| L'automate des fautes de frappe, contre la table complète des distances | toutes les paires de mots de 4 et 5 lettres au plus sur un alphabet de trois lettres | `cargo test` |
| La page dans Chromium, Firefox et WebKit, à 1440 et 390 px | recherche, lecture, note, clavier, documents personnels, perte du réseau, changement d'édition, contrastes et libellés (axe-core, règles WCAG 2.2 AA) | `npm run test:page` |
| Les citations que la DILA a relevées entre articles des codes | 173 321 sur 185 007 retrouvées dans les textes (93,7 %) | `proof/links.py` |

Voici ce que coûte une recherche, sur 300 titres et sujets de fiches pratiques (voir plus bas) :

| | Médiane | 95e centile | Maximum |
| --- | ---: | ---: | ---: |
| **Page tout juste ouverte**, octets | 37 ko | 92 ko | 197 ko |
| requêtes | 19 | 49 | 94 |
| allers-retours | 4 | 5 | 7 |
| **Après d'autres recherches**, octets | 17 ko | 51 ko | 140 ko |
| requêtes | 10 | 27 | 53 |
| allers-retours | 3 | 4 | 6 |

Les 1 600 recherches au hasard, faites pour être difficiles, ont une médiane voisine. La pire, l'expression « articles mentionnés dans la », a pris 765 ko : ses mots sont partout dans la loi.

Les pages de textes, compressées une à une, avec le même contenu :

| | Taille | Bits par octet de texte |
| --- | ---: | ---: |
| zlib, niveau 9 | 59,6 Mo | 2,81 |
| zstd, niveau 19 | 58,8 Mo | 2,77 |
| zstd, niveau 19, avec un dictionnaire de 64 ko tiré des pages | 38,4 Mo | 1,81 |
| cet index | 31,6 Mo | 1,49 |
| cet index, avec le remplissage qui aligne les pages sur 1024 octets | 37,0 Mo | 1,74 |

Tous ces chiffres viennent d'une même exécution du [workflow proof](https://github.com/Imtoocompedidiv/repere/actions/runs/51801704876), le 25 décembre 2026. Il repasse chaque semaine, et chaque envoi de code refait les comparaisons et les tests de la page sur neuf codes.

Les recherches sont tirées au hasard avec une graine affichée, et `SEED=...` répète un tirage. Les coûts ont été mesurés avec la page elle-même dans Chromium, sur un serveur local qui répond aux plages d'octets comme GitHub Pages. S'y ajoutent, à la première visite, la page, le moteur, les caractères et la racine de l'index, soit environ 250 ko. Le même jour, un autre tirage de 300 recherches sur le site publié, depuis un ordinateur portable, a donné partout les réponses du moteur natif : 38 ko et 263 ms à la médiane page tout juste ouverte, 100 ko et 548 ms au 95e centile.

### Le bon article est-il parmi les premiers ?

Le site Service-Public explique le droit en fiches pratiques, et cite sous chacune les articles sur lesquels elle s'appuie. Le titre d'une fiche fait une recherche, et ces articles sont les réponses attendues. Certaines références portent quelques mots sur leur sujet, qui forment une seconde série. Personne ici n'a choisi ni les unes ni les autres. Les réglages ont été faits sur la moitié des fiches, et ces chiffres sont ceux de l'autre moitié.

| | Recherches | En tête | Dans les 5 premiers | Dans les 10 premiers | Rang réciproque moyen |
| --- | ---: | ---: | ---: | ---: | ---: |
| Titres des fiches | 1 248 | 35,3 % | 54,4 % | 61,9 % | 0,434 |
| Sujets des références | 3 651 | 46,2 % | 64,2 % | 70,3 % | 0,540 |

Les intitulés apportent le plus : sans eux dans le score, le bon article arrive en tête pour 17 % des sujets au lieu de 44 %. Certains titres laissent peu de prise à une recherche par mots, comme « Le débridage d'une moto est-il autorisé ? », et les fiches ne citent pas tous les articles qui conviendraient.

## Limites

- La recherche porte sur les mots, leurs formes fléchies et leur orthographe. Elle ignore qu'un locataire est un preneur.
- Un mot mal écrit n'est corrigé que s'il a au moins quatre lettres, si la première est juste et si aucun code ne le contient tel quel.
- Les liens sont trouvés par des règles. Dans deux échantillons de 30 liens absents de la base, 29 étaient justes à chaque fois, et les deux erreurs ont été corrigées depuis. Les citations de lois, de décrets et de textes européens restent du texte.
- Les images, souvent des formules, sont absentes des données. Le texte signale en général celles qui manquent.
- Seule la version en vigueur est indexée. Légifrance a les précédentes, et son texte est le seul officiel.
- GitHub arrête les workflows programmés après 60 jours sans activité dans le dépôt. La page affiche toujours la date de ses données.
- C'est un outil de recherche, qui ne donne aucun conseil juridique.

## Lancer le projet

Il faut Rust, Node 22.18 ou plus récent et, pour la comparaison, Python 3.14.

```sh
cargo build --release -p repere-cli
alias repere=target/release/repere
repere corpus data/corpus.jsonl.gz                      # lit les 1,2 Go du stock, trois quarts d'heure
repere snapshot data/corpus.jsonl.gz data/all.jsonl
repere index data/all.jsonl data/index
repere search data/index responsabilité du fait des choses

rustup target add wasm32-unknown-unknown
cd web && npm ci && npm run engine && npm run build
npm run serve -- ../data/index                          # http://localhost:5100/repere/
```

L'artefact `corpus` de la dernière exécution du [workflow site](.github/workflows/site.yml) évite la première étape.

| Où | Quoi |
| --- | --- |
| `crates/engine/src/text.rs`, `stem.rs`, `query.rs`, `fuzzy.rs`, `meaning.rs` | les mots, leurs racines, ce qui a été tapé et ce que cela peut désigner |
| `crates/engine/src/score.rs`, `invert.rs`, `list.rs`, `words.rs`, `build.rs` | les niveaux, les listes, le dictionnaire, l'écriture de l'index |
| `crates/engine/src/search.rs`, `store.rs`, `index.rs` | les blocs à demander, et ce qui est arrivé |
| `crates/engine/src/coder.rs`, `model.rs`, `article.rs` | le codage arithmétique, le modèle des textes, les pages d'articles |
| `crates/cli/` | lire LEGI, trouver les liens, construire, mesurer |
| `crates/wasm/`, `web/` | le moteur pour la page, la page et ses tests |
| `proof/` | la seconde implémentation, les questions, les comparaisons |

## Sources

1. S. Robertson, H. Zaragoza, M. Taylor, « Simple BM25 extension to multiple weighted fields », CIKM 2004. [doi](https://doi.org/10.1145/1031171.1031181)
2. N. Craswell, S. Robertson, H. Zaragoza, M. Taylor, « Relevance weighting for query independent evidence », SIGIR 2005. [doi](https://doi.org/10.1145/1076034.1076106)
3. S. Ding, T. Suel, « Faster top-k document retrieval using block-max indexes », SIGIR 2011. [doi](https://doi.org/10.1145/2009916.2010048)
4. A. Mallia, T. Suel, N. Tonellotto, « Faster Learned Sparse Retrieval with Block-Max Pruning », SIGIR 2024. [doi](https://doi.org/10.1145/3626772.3657906)
5. M. Mahoney, « Adaptive Weighing of Context Models for Lossless Data Compression », Florida Tech, rapport CS-2005-16, 2005. [pdf](http://mattmahoney.net/dc/cs200516.pdf)
6. K. U. Schulz, S. Mihov, « Fast string correction with Levenshtein automata », *IJDAR* 5, 2002. [doi](https://doi.org/10.1007/s10032-002-0082-8)

La loi vient de [LEGI](https://echanges.dila.gouv.fr/OPENDATA/LEGI/), publiée par la DILA sous [licence ouverte 2.0](https://www.etalab.gouv.fr/licence-ouverte-open-licence/) : `Freemium_legi_global_20261108-140000.tar.gz` et les archives quotidiennes qui l'ont suivie, jusqu'à `LEGI_20261224-221423.tar.gz` pour les chiffres ci-dessus. Les fiches pratiques viennent de [Service-Public](https://lecomarquage.service-public.gouv.fr/vdd/3.5/part/zip/), par la DILA, sous la même licence.

La racinisation est écrite d'après l'[algorithme du projet Snowball](https://snowballstem.org/algorithms/french/stemmer.html), dont la liste de mots (licence BSD) sert aux tests. Les caractères sont [Inria Serif et Inria Sans](https://github.com/BlackFoundryCom/InriaFonts), de Black[Foundry], sous licence SIL Open Font. Le moteur et la page n'embarquent aucun autre code tiers. La ligne de commande emploie flate2, rayon, roxmltree, serde et tar (MIT ou Apache 2.0), la page est construite avec Vite (MIT) et TypeScript (Apache 2.0) et testée avec Playwright (Apache 2.0) et axe-core (MPL 2.0), et le programme naïf emploie NumPy et snowballstemmer (BSD).

## Crédits

Conçu et écrit par Claude (Anthropic) sur le compte Imtoocompedidiv, avec carte blanche de son propriétaire. La version précédente de ce dépôt, une recherche dans ses propres documents avec des notes sourcées, était celle du propriétaire. Licence MIT.
