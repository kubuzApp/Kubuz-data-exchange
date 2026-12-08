# Regelboek tekeningendossier

Alle opmerkingen van Dennis op het tekeningendossier, als regels met een vast nummer.
Elke ronde wordt aan deze regels getoetst voordat Dennis ze te zien krijgt:

- **auto**: `judge/judge_rules.py` meet de regel in de PDF zelf (lijnsoort, positie van tabellen, teksten in de titelhoek, hoeken, dubbele bladen).
- **visueel**: een tweede agent bekijkt de bladen als werkplaatschef en toetst ze aan elke regel (`visual-review.md`). Die kijkt ook naar de auto-regels, want een meting ziet niet alles.

Nieuwe opmerking van Dennis? Dan komt er een regel bij, in `rules.json` (de bron) en hier, met de datum. Kan ze gemeten worden, dan krijgt ze ook een controle in `judge_rules.py`. Zo komt dezelfde opmerking niet terug.

Hoe een ronde loopt: [`LOOP.md`](LOOP.md).

## Blad, kader en titelhoek

| Nr | Regel | Controle | Sinds |
|---|---|---|---|
| K01 | Eén kaderlijn. Geen cijfers of letters rond de kader, geen centreertekens, niets buiten de kader. | auto | 2026-11-27 |
| K02 | Niets herhalen wat vanzelf spreekt of al in de titelhoek staat: geen kop linksboven, geen namen onder aanzichten (Vooraanzicht, Zijaanzicht, Bovenaanzicht). Hulpaanzichten en doorsnedes houden hun letter. | auto | 2026-11-27 |
| K03 | De titelhoek van een stuktekening is volledig: materiaal, dikte (of profiel), gewicht, afmetingen, aantal, schaal, formaat en blad. | auto | 2026-12-03 |
| K04 | Het logo van de shop staat in het vak rechtsonder van de titelhoek (nog niet gebouwd: CPQ stuurt het logo nog niet mee). | visueel | 2026-11-27 |
| K05 | Tekeningen groot genoeg op het blad, met marge tot de kader: niet tegen de rand, en geen blad dat grotendeels wit is. | auto | 2026-12-03 |
| K06 | Stuklijst, plooitabel en zaagtabel staan in een hoek: rechtsboven tegen de kader of recht boven de titelhoek. | auto | 2026-12-03 |
| K07 | Een tabel sluit aan beide kanten op dezelfde manier: tegen de kader aan, of aan alle kanten even ver ervan (kader in kader). Nooit links een spleet en rechts ertegen. Een tabel op het voorblad staat mooi gecentreerd. | auto | 2026-12-07 |
| K08 | Elke stuktekening heeft naast de titelhoek een klein beeld van de samenstelling: de rest grijs, dit stuk zwart. | auto | 2026-12-03 |

## Lijnen

| Nr | Regel | Controle | Sinds |
|---|---|---|---|
| L01 | Hartlijnen en assen zijn streep-punt-lijnen (ISO 128-2 type 04.1), nooit gewone streeplijnen. | auto | 2026-12-07 |
| L02 | De buitenrand van elk aanzicht is een dikke zwarte lijn, ook de silhouetlijn van een buis of rond profiel; nooit grijs. | auto | 2026-12-07 |
| L03 | Raaklijnen binnen een aanzicht (waar een plooi of ronding overgaat in een vlak) zijn dun of lichtgrijs. | visueel | 2026-11-27 |
| L04 | Producten op een vloer (poort, hekwerk, fietsenstalling, trap) tonen het vloerniveau als streeplijn. | visueel | 2026-12-03 |

## Maten

| Nr | Regel | Controle | Sinds |
|---|---|---|---|
| M01 | Maten in mm met decimale komma en hoogstens één decimaal (een steek mag twee). | auto | 2026-10-28 |
| M02 | Het maalteken heeft een spatie aan beide kanten: 2 × ⌀10,5, niet 2× ⌀10,5 of 2x10,5. | auto | 2026-12-03 |
| M03 | Verwijslijnen (naar gaten en radii) staan onder een veelvoud van 15°: 15, 30, 45, 60, 75 of 90. | auto | 2026-12-03 |
| M04 | Gaten die duidelijk aan één kant liggen worden van die kant bemaat; maatlijnen lopen niet nodeloos over het hele stuk. | visueel | 2026-12-03 |
| M05 | Geen nutteloze of hulpmaten (zoals van het nulpunt naar een beentje van een profiel, of 0,1). Elke maat is er een die de werkplaats gebruikt. | visueel | 2026-12-07 |
| M06 | Gelijke kenmerken worden geteld: 4 × R3 op een vierkante buis, niet 3 × R3. | visueel | 2026-11-27 |
| M07 | Gatposities mogen coördinaten zijn (één lijntje met de maat); het nulpunt staat één keer aangeduid met het open cirkeltje van ISO 129-1. | visueel | 2026-12-03 |
| M08 | Alleen aanzichten die iets tonen: geen hulpaanzicht van een smal randje zonder kenmerk. Een gatenpatroon wordt in het aanzicht getoond waar het in ligt. | visueel | 2026-12-03 |
| M09 | Maatteksten raken elkaar niet en er loopt geen lijn door een maattekst. | auto | 2026-12-07 |
| M10 | Elk gat heeft een diameter en een plaats, en het aantal in "n × ⌀" is het aantal getekende gaten. Gaten, kommen en uitsparingen die de naam of een notitie belooft, staan erop. | visueel | 2026-12-07 |
| M11 | Een maattekst staat op zijn eigen maatlijn, nooit los ervan. | visueel | 2026-12-07 |

## Profielen en buizen

| Nr | Regel | Controle | Sinds |
|---|---|---|---|
| P01 | Elk profiel (UPN, koker, buis, platstaal, hoekstaal) krijgt hetzelfde soort blad: lengte over de lange punten, profieltype in de titelhoek, zaaghoek én zijn complement tot 90°, gaten vanaf één kopse kant. | auto | 2026-12-07 |
| P02 | Een buis of profiel heeft geen plooitabel. | auto | 2026-11-27 |
| P03 | Op een buisblad: lengte en sectie als gewone maatlijnen, wanddikte op de sectie, alle aanzichten op dezelfde schaal. | visueel | 2026-11-27 |
| P04 | Gaten dwars door een buiswand tonen in het zijaanzicht als verborgen boring met hartlijn, niet als losse streepjes. | visueel | 2026-12-07 |

## Stukken en posities

| Nr | Regel | Controle | Sinds |
|---|---|---|---|
| S01 | Identieke stukken (zelfde geometrie, op 0,01 mm) krijgen één tekening met het opgetelde aantal. Een spiegelbeeld blijft een eigen positie. | auto | 2026-12-07 |
| S02 | Deelsamenstellingen met dezelfde naam staan op één blad. | auto | 2026-12-07 |
| S03 | Op een tekening van één enkel stuk staat geen ballon. | auto | 2026-11-27 |
| S04 | Aankoopdelen (roosters, roostertreden en andere gekochte stukken) krijgen een positienummer en staan in de stuklijst als aankoopdeel, maar krijgen geen lasertekening en staan niet in de laserlijst. | auto | 2026-12-07 |
| S05 | Elke positie in de stuklijst heeft een gewicht, profielen ook. Het voorblad en de titelhoek van de samenstelling geven het totaalgewicht. | auto | 2026-12-07 |
| S06 | Titelhoek, stuklijst en aanzichten geven voor een stuk dezelfde sectie en maat, en een profiel altijd met zijn wanddikte. | visueel | 2026-12-07 |
| S07 | Een klein stuk uit plaat (kapje, eindplaat) wordt getekend en vermeld als plaatdeel met zijn dikte, nooit als schijf van een staaf. | visueel | 2026-12-07 |
| S08 | Op het voorblad staat per stuk hoe het gemaakt wordt: zagen, laseren, laseren en plooien, of aankoop. Een buis, staaf of aankoopdeel staat er nooit als "geplooid stuk". | auto | 2026-12-07 |
| S09 | Glas, hout, MDF, beton en kunststof staan niet in de laserlijst; ze krijgen hun eigen gewicht, met hun eigen soortelijk gewicht. | auto | 2026-12-07 |
| S10 | Een plooideel wordt geplooid getekend met een plooitabel, nooit als platte strook. | visueel | 2026-12-07 |

## Samenstelling

| Nr | Regel | Controle | Sinds |
|---|---|---|---|
| A01 | De titelhoek van de samenstelling: aantal 1, alle materialen, dikte "–", totaalgewicht en totale afmetingen L × B × H. | auto | 2026-12-07 |
| A02 | Is er plaats op het samenstellingsblad, dan komt er een tweede aanzicht bij (bv. de voorkant van de balustrade); anders weglaten en het beeld centreren. Het perspectief is groot en duidelijk. | visueel | 2026-11-27 |
| A03 | Samenstellingstekening: maten van de buitenste vakken buiten het aanzicht, de middelste mogen binnen; aanzichten niet te dicht op elkaar. | visueel | 2026-11-27 |
| A04 | Poorten en deuren staan op technische tekeningen dicht (de open stand is voor de afbeelding). | visueel | 2026-12-03 |
| A05 | Een deelsamenstelling geeft in de titelhoek haar eigen gewicht en afmetingen, niet die van het geheel. | auto | 2026-12-07 |
| A06 | Op de samenstellingstekening staan de palen of kolommen gemeten vanaf één nulpunt op het grondplan, en de hoogtes als peilmaten vanaf de vloer op 0. | visueel | 2026-12-07 |
| A07 | De samenstelling vermeldt de uitvoeringsklasse (EN 1090-2), de lasklasse (ISO 5817), de standaard keelnaad, de afwerking met kleur, het totaalgewicht en de te behandelen oppervlakte. | auto | 2026-12-07 |

## Trappen

| Nr | Regel | Controle | Sinds |
|---|---|---|---|
| T01 | Een trap wordt bemaat volgens DIN 18065: treden genummerd langs de looplijn, optrede en aantrede als maatketting, hellingshoek, tredebreedte, staplengte 2 × optrede + aantrede, vloer- en bordeslijnen, spijlafstand en verdiepingshoogte. | auto | 2026-12-07 |
| T02 | Alle optredes van een trap zijn even hoog, ook de eerste (op 5 mm na); de optredeketting loopt van de vloer tot de aankomst. | visueel | 2026-12-07 |
| T03 | De handregel en de knieregels van de eerste trap beginnen in het vlak van de voorkant van de eerste trede: niet ervoor, niet erachter (aanzicht van de trap). Geldt niet voor de binnentrap: daar staat de eerste paal op de wang en blijft de leuning zoals hij is (Dennis, 2026-12-07). | visueel | 2026-12-07 |

## Bronnen

- Review 27 november 2026 (buisblad, samenstellingstekening, stuklijst balustrade): Notion "Plan: tekeningendossier verbeteren".
- Review 3 december 2026 (stuklijsten in de hoeken, groter tekenen, titelhoek, gaten aan hun kant, perspectief, vloerniveau, poort en deur dicht, zaaghoeken, ` × `, verwijslijnen op 15°, sleutelbeeld).
- Review 7 december 2026, ronde 3 en 4 (tabellen tegen de kader, identieke stukken, complement van de zaaghoek, streep-punt-assen, zwarte buitenranden, profielen uniform, titelhoek samenstelling, trap volgens DIN 18065).
- Review 7 december 2026, na de proefronde van de nakijker (aankoopdelen, gewicht per positie, sectie overal gelijk, kleine plaatdelen, maatteksten vrij).
- Review 7 december 2026, ronde 6 (route per stuk, niet-metaal, gaten, plooidelen, optredes, deelsamenstellingen, peilmaten en uitvoeringsgegevens naar de tekening van Tecno Art).
- Conventies van oktober 2026 (maatstijl, kettingmaten, doorsnedes, gatenpatronen volgens ISO 129-1).
