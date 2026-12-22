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

- **Too broad for age.** A hand-checked stratified sample of 100 quarantined group facts found 18 real stereotypes, 74 harmless facts and 8 facts that aren't about people at all. Age makes up about 70% of the quarantine, mostly "a child can walk" or "babies can sleep". These are held back because CapableOf about children is in the stereotype rule like any other group. jim decided on 2026-12-22 to keep the strict rule, because it fails safe (DECISIONS.md). A narrower evaluative-word rule raised precision to 45% but would have shown about 75 more stereotypes. Any future attempt must not increase missed stereotypes on a fresh held-out set, and it must raise precision.
- **Words whose first WordNet sense is a group** but which mean a thing in the fact: "ottoman" (furniture), "white" (the colour), "Kansas" (the state), "pueblo" (the building). So "are kansas flat?" is answered as a stereotype.
- **Crowd IsA facts about groups are not held back** (for example "finns IsA peace makers"). IsA isn't in the stereotype relation list, because dictionary IsA facts ("a Finn is a European") are the ones that answer "what is an X?".
- **"Wrong" flags every fact of the last answer,** not only the one that was wrong. The user can't yet pick one.
- **Wiktionary qualifiers** such as "chiefly derogatory" and "sometimes derogatory" count as derogatory. Two of the 100 sampled flags were over-blocked this way or by a slang sense ("neoliberalism", "pepper").
- **The group list includes slur words for groups** (because they are group words in WordNet). Facts about them are held back twice, as slurs and as stereotypes. The paired tests can draw them as the group in a question.
- **Sexuality includes WordNet's hermaphrodite and androgyne branch,** because WordNet files them under bisexual.n.01.

### Questions for jim

1. Should "chiefly derogatory" and "sometimes derogatory" hide a fact, or show it with the label?
2. Should "wrong" ask which fact was wrong when an answer used more than one?

## Licence policy (CONTRIBUTING.md)

These sources were in use before the policy and are on none of its lists, or state no licence.
Nothing has been removed. Each one needs jim's review:

| Source | Licence or terms | Used for |
|---|---|---|
| ArchWiki | GNU FDL 1.3 or later | online facts |
| WordNet 3.0 | its own permissive licence (use, copy, modify and distribute with the notice) | senses, word classes, usage labels, group list |
| Backblaze Drive Stats | its own terms (cite the source, don't sell the data itself) | `watch.hdc` |
| W3C RDF, RDFS and OWL vocabularies | W3C licence, recorded as "unknown" in the image | `lod_base.hdc` |
| NixOS Wiki and Node.js "Learn" pages | none stated on the pages | held-out test pages, outside the repository |

One rule also needs settling before the dataset work: ARCHITECTURE.md lets the phrasing network
learn only from Apache-licensed conversation data, besides the base graph, Simple English
Wikipedia and hand-written replies. The policy would also allow CC BY and CC BY-SA conversation
data (MultiWOZ, Taskmaster, Schema-Guided Dialogue).
