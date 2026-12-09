# ReelNotes á Mac – uppsetning

Uppsetningarskráin heitir **ReelNotes.dmg**. Hún virkar á öllum Mac-tölvum frá 2020 og síðar
(bæði M1/M2/M3/M4 og Intel, macOS 11 eða nýrra). Allt sem ReelNotes þarf fylgir með, líka ffmpeg
sem les myndböndin, svo **ekkert annað þarf að setja upp**.

## Setja upp á hverri Mac-tölvu
1. Afritaðu `ReelNotes.dmg` yfir á Mac-tölvuna (t.d. af sameiginlega netdrifinu) og tvísmelltu á hana.
2. Gluggi opnast: **dragðu ReelNotes yfir á Applications-möppuna**.
3. Lokaðu glugganum og ýttu á ⏏ við „ReelNotes“ í hliðarstikunni í Finder.
4. Opnaðu ReelNotes úr Applications (eða Launchpad).

### Fyrsta skiptið: „Apple getur ekki staðfest…“
ReelNotes er ekki undirritaður af Apple, svo Mac spyr einu sinni hvort það megi opna hann:

* **macOS 15 (Sequoia) og nýrra:** smelltu á *Done*, opnaðu **System Settings → Privacy &
  Security**, skrunaðu niður og smelltu á **Open Anyway** við „ReelNotes“, sláðu inn lykilorðið
  og smelltu aftur á **Open Anyway**.
* **Eldri macOS:** hægrismelltu á ReelNotes í Applications, veldu **Open** og svo aftur **Open**.

Eftir það opnast ReelNotes eins og hvert annað forrit.

Ef Mac segir að forritið sé „skemmt“ (gerist stundum ef skráin var sótt af netinu eða úr
tölvupósti): opnaðu **Terminal** og skrifaðu

    xattr -cr /Applications/ReelNotes.app

ýttu á Enter og opnaðu ReelNotes aftur.

## Tengja sameiginlega netdrifið
1. Í Finder: *Go → Connect to Server…* (Cmd+K) og t.d. `smb://netthjonn/Myndbond`.
2. Í ReelNotes: smelltu á **Mappa…** og veldu möppuna undir `/Volumes/…`, eða límdu slóðina í
   slóðareitinn efst í safninu.
3. Ef Mac spyr hvort ReelNotes megi opna skrár á netdrifinu: smelltu á **Allow / Leyfa**.

Mac og Windows nota sömu athugasemdaskrár, svo allir sjá sömu athugasemdir.

## Smíða nýja útgáfu (aðeins fyrir þann sem sér um ReelNotes)
Á Mac með Rust uppsettu: tvísmelltu á **Smida-Rynir-a-Mac.command** (eða keyrðu
`sh packaging/build-mac.sh`). Ný `ReelNotes.dmg` birtist í `dist`. ffmpeg fyrir Mac liggur í
`packaging/mac-ffmpeg/` og fer sjálfkrafa inn í forritið.
