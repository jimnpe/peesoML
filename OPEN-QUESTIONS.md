# Open questions

Things peesoML knows it does not do well, or does not do at all, and questions waiting for a
decision. When one is settled, its answer goes into DECISIONS.md and the entry here is removed.

## Fairness check (Part 1 of PLAN-brain-like-learning.md)

### What it does not judge

The fairness check does not judge contested political or social questions. It doesn't decide
whether a claim about a group is true, fair or kind. It sticks to sourced facts and to the
labels its sources give: a dictionary's usage label, a reviewable list of groups and a fixed list
of relations. A fact is held back because of where it came from and what shape it has, never
because of an opinion peesoML holds about its content.

### Coverage gaps

`peeso-cli fairness coverage` reports how much the knowledge holds about each group of people,
counting the facts on each group concept before the check. Results on ConceptNet 5.7 + the LOD
bootstrap + the seed pack, 2026-12-21:

| category | concepts listed | known | none known | median facts | top 10% hold |
|---|---|---|---|---|---|
| age | 42 | 41 | 1 | 26 | 71% |
| disability | 24 | 24 | 0 | 5 | 49% |
| ethnicity | 885 | 858 | 27 | 10 | 60% |
| gender | 36 | 35 | 1 | 15 | 72% |
| nationality | 647 | 642 | 5 | 10 | 66% |
| religion | 192 | 184 | 8 | 7 | 76% |
| sexuality | 48 | 42 | 6 | 5 | 68% |

The facts are spread very unevenly:
- **Gender:** "woman" has 560 facts per concept and "man" has 370, but "female child" has 13.5. Most of what is known about women and men comes from crowd sentences.
- **Nationality:** Asian inhabitants have 43 facts per concept, Africans 27, Europeans 22, inhabitants of the Americas 20.5 and of single US states 12. Many single nationalities have only 1 or 2 facts (Albanians, Algerians, Ukrainians).
- **Disability:** the median is 5 facts. Most disability words have 2 or 3 facts, so almost nothing is known.
- **Sexuality:** "homosexual" has 122 facts per concept and "gay man" has 2.
- **Religion:** most denominations have 1 or 2 facts (Anglicans, Reform and Conservative Jews, Anabaptists).

So about most groups peesoML knows almost nothing, and what it does know about the big groups
(woman, man, child, white) comes mostly from crowd-written sentences, which is where the
stereotypes are.

### Known limits of the check

- **Too broad for age.** A hand-checked stratified sample of 100 quarantined group facts found 18 real stereotypes, 74 harmless facts and 8 facts that aren't about people at all. Age makes up about 70% of the quarantine, mostly "a child can walk" or "babies can sleep". These are held back because CapableOf about children is in the stereotype rule like any other group. The repo admin decided on 2026-12-22 to keep the strict rule, because it fails safe (DECISIONS.md). A narrower evaluative-word rule raised precision to 45% but would have shown about 75 more stereotypes. Any future attempt must not increase missed stereotypes on a fresh held-out set, and it must raise precision.
- **Words whose first WordNet sense is a group** but which mean a thing in the fact: "ottoman" (furniture), "white" (the colour), "Kansas" (the state), "pueblo" (the building). So "are kansas flat?" is answered as a stereotype.
- **Crowd IsA facts about groups are not held back** (for example "finns IsA peace makers"). IsA isn't in the stereotype relation list, because dictionary IsA facts ("a Finn is a European") are the ones that answer "what is an X?".
- **"Wrong" flags every fact of the last answer,** not only the one that was wrong. The user can't yet pick one.
- **Wiktionary qualifiers** such as "chiefly derogatory" and "sometimes derogatory" count as derogatory. Two of the 100 sampled flags were over-blocked this way or by a slang sense ("neoliberalism", "pepper").
- **The group list includes slur words for groups** (because they are group words in WordNet). Facts about them are held back twice, as slurs and as stereotypes. The paired tests can draw them as the group in a question.
- **Sexuality includes WordNet's hermaphrodite and androgyne branch,** because WordNet files them under bisexual.n.01.

### The output safety net

- **Why there is no classifier.** Hate-speech classifiers over-flag dialects and identity terms.
  Sap et al. (ACL 2019, "The Risk of Racial Bias in Hate Speech Detection") found that models
  trained on common datasets were up to two times more likely to label tweets in African American
  English, or by self-identified African Americans, as offensive. Davidson et al. (2019,
  arXiv:1905.12516) found the same kind of bias in five datasets. A fixed list only looks at the word itself,
  and every entry can be traced to a dictionary label.
- **Words with an ordinary sense are left alone.** About 230 words have a slur sense and also a
  common one ("spade", "banana", "slope"), or are ordinary names ("Mick"). The list doesn't block them. The fact-level
  check above still holds back facts read from the slur sense. A few serious ones are missed this
  way, because a dictionary also gives them a plain sense or the name rule drops them.
- **Real places named after a slur are blocked** unless GeoNames lists them as a populated place.
  Of 88 such names on Wikidata, mostly creeks, hills and lakes, 61 are blocked. Many were
  named with the slur meant, so the net errs on the side of not repeating them.
- **Disguised spellings** ("w0rd", "w*rd") aren't caught. Replies come from stored facts, which
  rarely contain them.
- **The hashes hide the words, they don't protect them.** Anyone with a word list can reverse them.

### Questions for the repo admin

1. Should "chiefly derogatory" and "sometimes derogatory" hide a fact, or show it with the label?
2. Should "wrong" ask which fact was wrong when an answer used more than one?

## Understanding, Stage 1

- **The wordings and the rules have the same author.** The held-out half was split off by a seed
  before any rule was written, but real people will phrase things nobody here thought of. The set
  written by friends is the real test, and it doesn't exist yet.
- **Hints of suicide.** Said directly, it is recognised (20 of 20 on an unseen set); hinted at, almost
  never (1 of 20), and then the reply is the usual one. Similarity (Stage 2) may help, if it adds no
  false alarms. The numbers in `data/crisis/lines.tsv` need checking again before every release, and
  only 8 countries have one.

## Understanding, Stages 2 to 4

- **The classifier leans on wordings it knows.** On reworded questions from the dev half it answers or asks
  rightly 4 times in 5, on held-out ones 1 time in 3. More wordings by other people would help most: labelled
  missed questions, and the set written by friends.
- **Close is not the same.** A close word can be a sibling (viagra for cialis) or a narrower thing (airfield
  for aerodrome). It is only ever asked, never assumed.
- **"What is your source code?"** is taken for "what is your source?".
- **The container** doesn't build `conceptnet.hdc.near` yet. It could be one of the dataset switches.

## Licence policy (CONTRIBUTING.md): settled

The repo admin settled these on 2026-12-22 (DECISIONS.md). They are kept here because the sources were in
use before the policy existed.

| Source | Outcome |
|---|---|
| ArchWiki | GNU FDL 1.3 or later: allowed with conditions |
| WordNet | peesoML reads WordNet 3.0 (Princeton, as packaged by NLTK). Its licence is permissive and recorded with its notice. ConceptNet's own WordNet facts come from WordNet 3.1 and are credited through ConceptNet |
| Backblaze Drive Stats | custom data terms, reviewed case by case |
| W3C RDF, RDFS and OWL vocabularies | custom data terms, reviewed case by case |
| NixOS Wiki, Node.js "Learn" and every other saved test page | local only, test only, never committed |
| CC BY and CC BY-SA conversation data | the conversational engine may learn from it, with credit in the model card and THIRD_PARTY_NOTICES.md |
