# Drzewa, ścinanie, łupanie, ogień: raport badawczy

Data: 2026-12-20. Tylko research: w kodzie nic nie zmieniono.
Źródła: `refs/swash` (commit 339d120, 2026-12-18) i filmy z `C:\Users\Ernest\Downloads`.
Klatki są w `B:\Saltbound_work\video_frames\` (873 pliki JPG, 51 MB).

## 0. Najważniejsze na start

1. **`The Most Realistic Game.mp4` nie ma drzew ani ognia.** Obejrzałem cały film (314 s, klatka co 1 s, wykrywanie cięć scen). Są w nim: kopanie w piasku, podnoszenie kamieni („This rock is too heavy to lift…”, „UNLIMITED LIFT WEIGHT CHEAT”), doły zalewane wodą, widoki pod wodą, „tsunami”, noc, ryte znaki na głazie odłupkiem („HELLO”, gwiazdka; ok. 96–108 s i 188 s) i napis „A game is coming!”. Nie ma żadnej palmy, ścinania ani ognia.
2. **Ścinanie, łupanie i ogień są w drugim pliku z tego folderu: `Can we cut trees.mp4`** (176,7 s, 854×480, 30 fps). Pobrano go razem z pierwszym (Dec 20 06:51). Rozdział 2 opisuje ten film. `videoplayback.mp4` to wersja 1080p60 filmu „The Most Realistic Game” (ta sama długość, 313,9 s). Użyłem jej tylko do zbliżeń.
3. **Oba filmy wyglądają na wersję deweloperską swash** (Zicore). Zgadzają się: granitowe głazy z tym samym cieniowaniem, swash i piana, piasek z ripplami, licznik FPS w prawym górnym rogu, „god mode” do podnoszenia, palmy z TreeGen i ognisko z plażą lagunową. **W publicznym repo swash nie ma jednak ani ścinania, ani łupania, ani rozprzestrzeniania ognia.** Jest roślinność animowana wiatrem, statyczne ognisko-sprite z punktowym światłem i shader zwęglonego drewna (rozdz. 1). Reszta to najpewniej nieopublikowany kod autora. Techniki z rozdziału 3 to więc moje wnioski z obrazu, nie odczyt z kodu.

---

## 1. Co ma swash (`refs/swash`)

### 1.1 Drzewa i krzewy: `src/world/flora/`

| Plik | Rola |
|---|---|
| `Flora.ts` (705 linii) | Instancjonowane rośliny sceny (tylko laguna, plaża ich nie ma). Rozmieszczenie raz przy ładowaniu (dart throwing na zbake'owanym gruncie `scene_flora` 512²), 1945 roślin. Co klatkę na CPU: frustum culling, wybór LOD (odległość/wysokość), dithered cross-fade. Pnie jako kapsuły kolizji (`Flora.trunks`). |
| `flora.wgsl`, `plant.wgsl` | Vertex pulling z jednego storage buffera (6 słów na wierzchołek: pozycja snorm16, waga kołysania, normalna, uv, tint, dane wiatru z TreeGen). Wiatr `flora_wind()`: kołysanie całej rośliny ∝ (udział wysokości)², podmuchy biegnące z wiatrem, ruch korony rosnący z odległością od pnia, trzepotanie liści z fazą i sztywnością na liść. Pozycja jest liczona dwa razy (teraz i w poprzedniej klatce) dla motion vectors / TAA. Liście: alpha-test, oświetlenie z obu stron i transmisja, samocień korony (`flora_crown`), GGX. Kora: normal map bez tangentów (Schüler). |
| `Impostors.ts`, `impostor.wgsl` | Najdalszy LOD to impostor oktaedryczny (8×8 widoków półsfery po 128 px, bake na GPU przy ładowaniu), parallax jednym krokiem, coverage dithered pod TAA, Toksvig. |
| `manifest.json` | Gatunki: `palm_a`, `palm_b` (kokos, 13,5 m), `tamanu`, `hibiscus`, `seagrape`, `pandanus`, `creeper`, `fern`. Bounds, korona, 4 LOD-y. |
| `tools/assets/flora.mjs` | Generator offline. Uruchamia **TreeGen Studio** (MIT, ProcThreeTree) w Node, a paproć bierze z Poly Haven (CC0). Wynik: `public/assets/flora/flora.bin.zst` (3,0 MB), `leaves.ktx2` (BC7, mipy z zachowaniem coverage), `bark.ktx2`, `bark-normal.ktx2`. **Gotowe assety są w naszym checkoutcie** (`refs/swash/public/assets/flora/`, 4,4 MB). BC7/KTX2 wczytamy wprost w Vulkanie. |
| `docs/notes/lagoon.md` | Opis sceny, rozmieszczenia, LOD i budżetu. Na RTX 5090 rośliny kosztują 0,3–0,6 ms przy 720p, cienie flory 0,09–0,46 ms. |

### 1.2 Drobna roślinność: `src/world/life/` + `docs/notes/life.md`

Trawa morska (Zostera), wodorosty (Fucus, Ulva) na kamieniach i marram na wydmach. Wszystko proceduralne, rozsiewane co klatkę (`scatter.wgsl`) z indirect draw. Pochylenie z pola sprężyn (`field.wgsl`: pod wodą prąd, na sucho wiatr z podmuchami). Warto zapamiętać jedną rzecz na później: **wodorosty poza wodą „opadają”**. Fronds kładą się na kamieniu (z mapy solidów) albo na piasku, a z boku głazu zwisają. To ten sam problem co liście palmy leżącej na ziemi (rozdz. 3.3). Koszt: 0,07–0,11 ms.

### 1.3 Ogień: `src/world/camp/` i powiązane

| Plik | Co robi |
|---|---|
| `Camp.ts` | Jedno ognisko na scenę („mood”), zapalane o zmierzchu. Siła rośnie ze stałą czasową 2 s. **Migotanie: trzy random walki (τ = 1,6 s, 0,35 s, 0,09 s)**, `target = 1 + 0.1 w0 + 0.08 w1 + 0.05 w2`, wygładzone 40 ms. Światło to jeden punkt: ok. 2500 lm przy 1900 K (`FIRE_RGB = [1.0, 0.43, 0.12]`), zasięg 16 m, płomienie do 0,85 m. Popiół (charcoal w środku, postrzępiony brzeg w osmalony piasek) to solid z ciałem fizycznym. Do tego robaczki świętojańskie i grading. |
| `camp.wgsl` | **Płomienie, żar i iskry to sprite'y czystego światła** (blending One/One, bez zapisu głębokości i bez cienia), rysowane po wodzie z własnym testem głębokości. `camp_flames()`: języki z fbm przesuwanego w górę (`rise = t·1.9`), kilka języków obok siebie (cos), zwężanie ku górze, odrywanie końcówek. `camp_glow(heat)`: rampa sadzy od ciemnej czerwieni do bladej żółci, radiancja ∝ 0,08h + 2,2h³ (blackbody na skróty). `camp_embers`: komórki Voronoi „oddychające” sinusem, z pęknięciami. `camp_sparks`: 12 iskier na sprite, analitycznie (wznoszenie, dryf, gaśnięcie). Sprite płomienia jest cylindryczny i odchyla się do tyłu, gdy patrzymy z góry. `camp_daylit`: w dzień płomienie są jaśniejsze, żeby było je widać przy niskiej ekspozycji. |
| `render/common.wgsl` `fire_light(p,n)` | Natężenie od punktu: `I·facing/(r²+0.12)`, wygaszane przy zasięgu. Używają go piasek, solidy, rośliny i „life”. **Bez cieni.** Na liściach `flora_fireShade` zastępuje cień samocieniem korony. |
| `world/rocks/rockMaterial.ts` (l. 123–142) | **Zwęglone drewno** (`Placement.char`, ujemne `data.w`): wzdłuż osi kawałka przypalenie przechodzi w węgiel, a węgiel w popiół na końcu. „Checks” to pęknięcia w poprzek i wzdłuż włókien (fract + szum), węgiel ma albedo 0,014–0,045, popiół 0,3, roughness 0,92. To statyczna dekoracja ogniska. |
| `audio/dsp/nature.ts` `class Fire` | Syntezowany dźwięk ognia: szum (roar), ok. 18 trzasków na sekundę o rozrzuconej wielkości, pyknięcia, syki. Spatializowany, poziom ∝ siła/odległość. |
| `docs/notes/lagoon.md` „Camp and mood” | Opis i pomiary: ogień plus plankton to najwyżej +0,3 ms przy 720p. |

### 1.4 Czego w swash NIE ma (sprawdzone grepem: fracture, shatter, crack, split, chop, axe, burn, smoke, ember, voronoi, debris)

- Nie ma ścinania, nacinania, łamania ani przewracania drzew. Pnie to wyłącznie statyczne kapsuły (`Engine.obstacle`).
- Nie ma fizyki liści ani gałęzi. Jest tylko wiatr w vertex shaderze, bez kolizji z gruntem dla drzew.
- Nie ma łupania drewna ani kamienia, żadnego fracture ani boolean cut. Kamienie są skanami lub z Blendera (`tools/assets/blender/*`) i pozostają w całości.
- Nie ma rozprzestrzeniania się ognia, paliwa ani wilgotności. Ognisko jest jedno, statyczne i włączane porą dnia.
- Nie ma dymu.
- Nie ma cieni od ognia ani ognia w GI.
- Nie ma materiału wnętrza drewna (słoje, włókna). Jest tylko zwęglenie powierzchni.

**Do wzięcia ze swash:** pipeline flory (assety, wiatr, impostory, LOD), sprite'y płomieni, żaru i iskier, migotanie, `fire_light`, shader zwęglenia, dźwięk ognia, logika „frondy leżą na gruncie” z `life/algae`.

---

## 2. Co pokazuje film `Can we cut trees.mp4`

Montaż jest cięty, a część z płonącym pniem to wyraźny time-lapse (niebo przechodzi z dnia w noc w ok. 6 s). Szybkości ognia nie da się więc zmierzyć. Czasy są w sekundach filmu. Pliki leżą w `B:\Saltbound_work\video_frames\trees\<segment>\`. Arkusze `sheet_*.jpg` to siatki 4×4 klatek z tego samego segmentu. Zestawienia 2×2 mają nazwy `trees\*_quad.jpg`.

| Czas | Co się dzieje | Kluczowe klatki |
|---|---|---|
| 0–2,8 | Kamyk w swashu, typowa scena swash. | `A_rocksplit/A_rocksplit_001..014` |
| **3,0–3,6** | **Łupanie kamienia (krzemieniarstwo).** Z szarego głazu odpada cienki, płaski odłupek z nieregularnym, postrzępionym obrzeżem. Spada, obraca się i leży obok. Powierzchnia przełomu jest prawie płaska, z drobną chropowatością, trochę jaśniejsza. Plamki tekstury biegną przez przełom, czyli tekstura jest 3D (object/world space), a nie UV. Odłupek służy potem jako „siekiera”. | `A_rocksplit_016..019`, `A_closeup_quad.jpg` |
| 4–23 | **Nacinanie palmy odłupkiem.** Odłupek trzymany „w powietrzu” (jak w swash) uderza w pień, a nacięcie rośnie z każdym uderzeniem. Nacięcie jest **opaską dookoła pnia** z jasnym, płowo-pomarańczowym, włóknistym drewnem i postrzępioną krawędzią. Głębokość rośnie skokowo. | `B_felling/B_felling_049` (18,0 s), `B_notch_quad.jpg` |
| **23,25–24,0** | **Przełamanie.** Górna część odsuwa się z pniaka, oba końce są postrzępione i włókniste. Pniak zostaje (ok. 1 m). | `B_felling_070/072/074`, `B_notch_quad.jpg` |
| 24,0–26,8 | **Upadek.** Pień z koroną to sztywne ciało obracające się wokół podstawy, ok. 2,5–3 s do ziemi. Przypomina obrót pręta, bez wyraźnego zawiasu. Pień się nie wygina. | `B2_impact/B2_001..032` (10 fps), `B2_impact/sheet.jpg` |
| 26,8–28,6 | **Korona po upadku.** Korona zostaje przy pniu, żaden liść nie odpada. Frondy od strony gruntu są „odgięte” do góry i na boki: korona leży jak wachlarz skierowany w niebo, a dolne frondy kładą się płasko na piasku. Brak widocznego odbicia i długiego bujania. Kształt ustala się prawie od razu (ok. 0,3 s). Ten sam układ korony widać później o zachodzie (113 s, 139 s). | `B3_settle/sheet.jpg`, `B3_*`, `B_landed_quad.jpg` |
| 29–36 | **Przecinanie leżącego pnia w poprzek.** Nacięcie ma pęki jasnych drzazg wzdłuż włókien. **Wióry** to małe, zakrzywione płatki jasnego drewna, wylatują z nacięcia i leżą potem na piasku z własnymi cieniami (trwały debris). Ok. 36 s odcięty klocek (ok. 1,5 m) toczy się po piasku. | `C_crosscut/C_crosscut_022/026`, `C_chips_quad.jpg` |
| 37–46 | Na piasku leżą suche, brązowe, cętkowane liście. To pojedyncze obiekty z cieniem, potem służą za podpałkę. | `C_crosscut_040`, `D_logsplit_005` |
| **47–54** | **Łupanie klocka wzdłuż.** Kamień uderza w klocek, z góry odchodzi płaska deska. Łupy mają **płaskie ściany z długim włóknem** (jasnobrązowe, w cieniu ciemniejsze), korę z pierścieniami palmy po zewnętrznej stronie i **poszarpane, drzazgowate końce**. Klocek dzieli się dalej na 3–4 deski lub ćwiartki. Kawałki są prostymi bryłami (walec przecięty płaszczyznami). | `D_logsplit/D_logsplit_028/031/036/046`, `D_split_quad.jpg` |
| 55–63 | Układanie desek (fizyka sztywnych ciał). | `D_logsplit/sheet_04.jpg` |
| **64–73** | **Rozpalanie.** Suchy liść zapala się. Płomień ma kilkadziesiąt cm, **biało-żółty rdzeń i pomarańczowy brzeg**, języki z odrywającymi się strzępami u góry, a kształt zmienia się całkowicie co ok. 0,25 s. Wokół jest wyraźna **różowo-pomarańczowa plama światła** na piasku (promień ok. 1–1,5 m), widoczna nawet w dzień w cieniu. Potem płomień przygasa do żarzącego się liścia. | `E_ignite/E_ignite_019/022/027`, `E_flame_quad.jpg` |
| 73–80 | Płonący liść pod deską. Płomień liże krawędź deski, deska się zajmuje. | `E_ignite_053`, `E_ignite/sheet_04.jpg` |
| 80–97 | Budowa ogniska z desek (stos krzyżowy), ogień w środku, plama światła na piasku. | `trees_sheets/t_03.jpg`, `t_04.jpg` |
| **98–114** | **Ognisko o zmierzchu.** Wiele ostrych języków **wyrasta z powierzchni polan**. Polana od strony ognia są oświetlone na pomarańczowo, końce ciemnobrązowe. Duża ciepła plama na piasku (kilka metrów). Dymu nie widać. | `F_campfire/F_campfire_040/044`, `F_flame_pair.jpg` |
| **118–129** | **Ogień na stojącej palmie** (time-lapse dzień → noc). Na wysokości ok. 1,5 m pojawia się zwęglona łata z **siecią pomarańczowo-żółtych świecących pęknięć** i drobnymi językami na sylwetce. **Front pali się w górę pnia.** Poniżej frontu zostaje ciemny węgiel z resztką żaru, powyżej nietknięta kora. W nocy pień świeci z bloomem, a z niego wylatują pojedyncze iskry. | `G_trunkburn/G_trunkburn_016/022/031/040`, `G_trunk_quad.jpg` |
| 129–133 | Leżący płonący pień. **Ogień przechodzi na suche liście na ziemi** (osobne małe płomyki na pojedynczych liściach), a pniak też płonie u góry. **Zielone krzewy obok się nie palą.** | `G_trunkburn_050`, `G_ground_quad.jpg` |
| 133–137 | Płonący kawałek wpada do wody, unosi się w falach i gaśnie (zostaje ciemny). | `G_trunkburn/sheet_04.jpg`, `sheet_05.jpg` |
| **139–152** | **Leżąca palma na brzegu.** Ogień idzie od odciętego końca wzdłuż pnia ku koronie. **Fala swash zmywa środek pnia i gasi ogień tam, gdzie mokro**, więc pali się tylko suchy koniec. Na zgaszonej części zostaje **nieregularny wzór czarnego węgla z białymi plamami popiołu** („moro”). | `G_trunkburn_076/100/113`, `G_ground_quad.jpg`, `G_trunkburn/sheet_06..08.jpg` |
| 158–163 | Zwęglony, mokry pień w przyboju, wzór węgla i popiołu dobrze widoczny. | `H_litter/H_litter_001..020` |
| **163–176** | **Suche frondy pod młodą palmą.** Mały płomień na zwisającym suchym liściu **pnie się w górę frondy** ku pniowi. Spalone listki ciemnieją, skręcają się i **odpadają, płonąc**, i zapalają małe ogniska na ziemi. Listki obok płomienia brązowieją i czerwienieją (nagrzanie). Zielone frondy wyżej się nie palą. Na końcu płomienie są w kilku miejscach na pniu młodej palmy. | `H_litter/H_litter_030/046/058/070`, `H_frond_quad.jpg` |

Czego nie widać na filmie: dymu (nawet nad dużym ogniskiem), żywego ognia w koronach zielonych palm, przewracania się płonących drzew i wpływu wiatru na płomienie.

Arkusze przeglądowe całych filmów:
- `trees_sheets/t_01..06.jpg`: „Can we cut trees”, 1 klatka/s, 30 klatek na arkusz, t = 30·(n−1) + indeks.
- `sheets/s_01..10.jpg` i `sheets_odd/o_01..06.jpg`: „The Most Realistic Game”, co 2 s.

---

## 3. Funkcje: jak to najpewniej zrobiono i jak to zrobić u nas

Nasz kontekst: Vulkan 1.3, GLSL compute, Rapier (`rapier3d` 0.36), kamienie jako atlas SDF 128³ na archetyp ray-marchowany w proxy boxach (`shaders/rocks/*`, `src/world/rocks/*`), heightfield GI z clipmapą (`shaders/lighting/gi_radiance.comp`, `gi_gather.comp`), domena 160 m.

Koszty GPU podaję szacunkowo dla RTX 5050 Laptop przy 1080p. Wychodzę od pomiarów swash na 5090 i przyjmuję, że 5050 Laptop jest ok. 5–6× wolniejszy.

### 3.0 Podstawa: drzewa w ogóle

- **Jak:** port Flora ze swash. Wczytanie `flora.bin.zst` (zstd, crate `zstd`), tekstury BC7 z KTX2 (crate `ktx2`), vertex pulling z SSBO, wiatr `flora_wind` przepisany na GLSL, 4 LOD-y z dithered fade i impostory. Pnie jako kapsuły w Rapier.
- **Koszt:** swash zmierzył 0,3–0,6 ms na 5090 przy 720p. U nas pewnie **1,5–3 ms** przy 1080p z impostorami i cieniami. Na 160 m domeny wystarczy kilkadziesiąt do kilkuset roślin, a nie 1945, więc realnie ok. 1 ms.
- **Trudne:** nasze cienie to raymarch heightfieldu, nie cascaded shadow mapy. Korony nie rzucą cieni bez dodatkowego mechanizmu. Są dwie drogi: mała shadow map tylko dla flory (cascade 0, ok. 0,3 ms) albo dodanie koron jako „okluderów” w GI (domy, tak jak swash `FarMap.canopy`).
- **Do frond-fizyki** potrzebny jest identyfikator frondu i parametr wzdłuż niego na wierzchołek. Obecny format ma tylko wagę od nasady do czubka (`w.x`) i fazę na liść (`w.y`). Faza jest stała na liść, więc może posłużyć do odtworzenia przynależności, ale pewniej będzie dorobić te pola w `flora.mjs` (TreeGen) albo napisać własny generator palm w Rust. Palma jest prosta: krzywa pnia z pierścieniami i ok. 20–25 frond jako paski z listkami.

### 3.1 Ścinanie (nacinanie → przełamanie → upadek)

**Co widać:** opaska nacięcia pogłębia się co uderzenie, wnętrze jest włókniste i jasne, przy pewnym progu pień się rozdziela, a górna część spada jako sztywne ciało razem z koroną. Zostaje pniak.

**Najpewniej:** proceduralny pień (generalized cylinder) z **profilem promienia modyfikowanym na żywo** w miejscu cięcia. Po przekroczeniu progu (pozostały przekrój < X% albo liczba uderzeń) obiekt dzieli się na dwa: pniak statyczny i dynamiczne ciało z pniem i koroną. Końce przełomu to zaszumiona „czapka” z drzazgami. Nie wygląda to na runtime Voronoi ani na pre-fracture: płaszczyzna przełomu jest zawsze tam, gdzie było nacięcie.

**U nas:**
1. **Pień jako parametryczny obiekt na CPU w Rust**: krzywa osi, promień r(s), szum kory. Mesh generujemy z parametrów. Zmiana w nacięciu = przebudowa kilku pierścieni (setki wierzchołków, mikrosekundy) i upload do małego bufora.
2. **Nacięcie** to tablica `cut[s_bin][kąt_bin]` (np. 32 × 24) z głębokością. Uderzenie zwiększa głębokość w łuku ok. 90° wokół kierunku ciosu i w pasie ok. 15 cm. Wierzchołki w pasie są wciągane do środka, a odsłonięta powierzchnia dostaje materiał „wnętrze drewna” (rozdz. 3.3, tekstura 3D).
3. **Przełamanie:** gdy pozostała powierzchnia przekroju (całkowana z `cut`) spadnie poniżej ok. 25%, dzielimy obiekt. Pniak zostaje statyczny w Rapier. Część górna to `RigidBody::Dynamic` z colliderem compound: 3–6 kapsuł wzdłuż pnia plus kula lub elipsoida dla korony z małą gęstością i dużym tarciem. Masa z objętości (palma: ok. 300–500 kg na pień 13 m).
4. **Kierunek upadku:** na 0,3–0,8 s dodajemy `RevoluteJoint` w miejscu pozostałego „zawiasu” (po przeciwnej stronie niż najgłębsze nacięcie, oś prostopadła do kierunku ciosu). Zrywamy go po przekroczeniu ok. 15–20° albo siły. Daje to przewracanie w stronę nacięcia, jak u drwala. Na filmie zawiasu prawie nie widać, więc można go pominąć i dać tylko mały impuls w stronę nacięcia.
5. **Kontakt z piaskiem:** mamy już port sand contact i water forces ze swash. Pień wgniecie piasek, a w wodzie będzie pływał (gęstość drewna palmy ok. 0,6–0,9 g/cm³ na sucho).
6. **Wióry:** przy każdym uderzeniu 3–8 małych sztywnych ciał (prostopadłościany lub kapsułki ok. 3 cm), bez kolizji między sobą. Po 1–2 s zamieniają się w statyczne instancje (debris decal mesh), żeby nie obciążać Rapiera. Do tego GPU-cząstki pyłu drzewnego (opcjonalnie).

**Koszt:** CPU poniżej 0,1 ms. GPU pomijalnie mało (kilka dodatkowych meshy). **Trudne:** spięcie animacji korony z ciałem sztywnym (frondy, rozdz. 3.2), motion vectors dla przebudowywanego mesha (trzymać poprzednią macierz ciała, a geometrię zmieniać tylko w pasie nacięcia) i wygląd włókien w nacięciu.

### 3.2 Liście i frondy po upadku

**Co widać:** korona zostaje w całości. Frondy, które wbiłyby się w grunt, odginają się do góry i na boki albo kładą płasko na piasku. Bujanie po uderzeniu jest krótkie. Nic się nie odrywa (poza scenami z ogniem, gdzie spalone listki odpadają).

**Najpewniej:** każdy frond to łańcuch z ograniczeniem „nad gruntem”. Albo prosty solver (verlet lub sprężyny na kościach frondu), albo kinematyczne gięcie w vertex shaderze z clampem do wysokości gruntu, jak wodorosty swash, które „leżą na kamieniu albo na piasku” z mapy solidów. Szybkie ustalenie się kształtu wskazuje na mocno tłumiony solver albo na sam clamp.

**U nas:**
- Stojące drzewa: tylko wiatr w vertex shaderze (port `flora_wind`), zero symulacji.
- „Obudzone” drzewa (padające, leżące, płonące): **compute pass verlet na kręgosłupach frondów.** 8 węzłów na frond, 25 frondów na palmę, czyli 200 węzłów na drzewo. Pozycje bieżące i poprzednie w SSBO. Ograniczenia: długość segmentu, zginanie (kąt do sąsiada z sztywnością rosnącą do nasady), przypięcie pierwszego węzła do transformu korony z Rapiera, grawitacja, opór powietrza i wiatr, **kolizja z gruntem** (wysokość piasku plus `solid_map` dla kamieni, już na GPU), wypór i opór w wodzie (mapa głębokości wody). 4–8 iteracji. Listki skinujemy w vertex shaderze po (id frondu, t wzdłuż frondu, offset). W okolicy węzła blisko gruntu dodatkowy clamp wierzchołka listka: y ≥ grunt + 1 cm, żeby listki leżały płasko.
- Usypianie: gdy energia łańcucha spadnie poniżej progu przez 2 s, zapisujemy kształt i wyłączamy symulację.
- Odpadanie spalonych listków (rozdz. 3.6): listek z `fuel = 0` odpina się i staje się cząstką (płonący płatek, opadanie z oporem i rotacją), która po wylądowaniu może zapalić paliwo na ziemi.

**Koszt:** 100 obudzonych palm × 200 węzłów × 8 iteracji to ok. **0,02–0,05 ms**. Skinning w vertex shaderze jest praktycznie darmowy. **Trudne:** dane wierzchołków (id frondu, t), motion vectors (bufor poprzednich pozycji węzłów) i niewybuchanie łańcucha przy uderzeniu (clamp prędkości, substepy w klatce uderzenia).

### 3.3 Łupanie pnia (klocka) na pół i na deski

**Co widać:** płaskie płaszczyzny podziału z długim włóknem, kora zostaje na zewnątrz, końce są poszarpane. Kawałki to wypukłe bryły: walec przecięty 1–3 płaszczyznami. Klocek łupie się wzdłuż osi, płaszczyzną przechodzącą mniej więcej przez punkt uderzenia.

**Najpewniej:** runtime plane slicing prostej, parametrycznej bryły z teksturą wnętrza w przestrzeni obiektu. Nie jest to Voronoi. Kawałki są za regularne, a liczba kawałków rośnie dokładnie z liczbą uderzeń.

**U nas (najprostsza i najmocniejsza droga):**
- **Klocek = walec (oś, długość, r(s)) ∩ do N ≤ 6 półprzestrzeni** w przestrzeni lokalnej. Każde uderzenie wzdłuż osi dodaje płaszczyznę (normalna prostopadła do osi, przez punkt uderzenia, z drobnym losowym skrętem) i dzieli obiekt na dwa: A z +płaszczyzną i B z −płaszczyzną. Oba dziedziczą poprzednie płaszczyzny.
- **Collider jest dokładny i tani:** walec ∩ półprzestrzenie jest **wypukły**. Bierzemy wierzchołki przekroju (wielokąt okręgu obcięty płaszczyznami) na 2 końcach i 2–3 pierścieniach, a Rapier `ConvexPolyhedron::from_convex_hull`. Masa i bezwładność z objętości (Rapier policzy z hulla).
- **Render:** albo mesh generowany na CPU (pierścienie obcięte płaszczyznami, ściany płaskie z flagą „wnętrze”, końce z zaszumionymi drzazgami), albo **SDF w ścieżce kamieni**: `max(sdCappedCylinder + kora, plane_i·p − d_i)` jest analityczny i tani. Raymarch kamieni dałby wtedy drewno „za darmo” (cienie i GI tak samo jak dla skał). Rekomendacja: mesh dla drewna, bo pierścienie palmy i kora potrzebują ostrych detali i normal mapy, a SDF dla kamieni.
- **Materiał wnętrza drewna to tekstura 3D proceduralna w przestrzeni klocka:** słoje `rings = fract(k·(length(p.xy) + szum))`, włókna wzdłuż osi z (anizotropowy szum rozciągnięty w z) i kolor rdzeń → biel. Dzięki temu ściana równoległa do osi sama pokazuje **długie włókno**, a koniec **słoje**, bez żadnego UV. U palmy kokosowej zamiast słojów są wiązki włókien (kropki na przekroju poprzecznym, smugi na podłużnym), co pasuje do filmu (płowo-pomarańczowe wnętrze z jaśniejszymi włóknami).
- **Poszarpane końce:** końce obcinamy płaszczyzną z fbm-displacement wzdłuż włókna (amplituda ok. 2–4 cm), plus kilka drzazg jako cienkich klinów w meshu.

**Koszt:** zerowy w skali klatki. **Trudne:** UX celowania (gdzie pada płaszczyzna), limit liczby kawałków i dobry wygląd drzazg.

### 3.4 Łupanie kamienia (odłupek, kliny)

**Co widać:** odłupek to płaski kawałek z nieregularnym obrysem. Przełom jest płaski z chropowatością, odrobinę jaśniejszy, a tekstura ciągnie się przez przełom (3D).

**Najpewniej:** cięcie bryły zaszumioną płaszczyzną (SDF albo voxel) albo pre-fracture. Pre-fracture odpada, bo kawałek odpada dokładnie tam, gdzie się uderza.

**U nas (idealnie pasuje do SDF):**
- Kawałek kamienia = archetyp z atlasu SDF + lista ≤ 4 płaszczyzn cięcia w przestrzeni lokalnej. Piece A: `max(d_rock, +(n·p − c) + η(p))`, Piece B: `max(d_rock, −(n·p − c) − η(p))`. η to fbm o amplitudzie ok. 1–3% rozmiaru. Dla „muszlowego” przełomu krzemienia można dodać koncentryczne fale od punktu uderzenia: `η += a·sin(k·|p − p_hit|)·exp(−…)`.
- **Dwie opcje renderu:**
  - (a) płaszczyzny w danych instancji, ewaluowane w raymarchu: +kilka ALU na krok, bez pamięci;
  - (b) **ponowny bake kawałka do wolnego slotu atlasu** przez `rock_bake.comp` z zastosowanym cięciem: 128³ to 2 M wokseli, ok. 0,1–0,2 ms jednorazowo. Kawałki rekurencyjne nie mają wtedy żadnego kosztu per-pixel.
  - Rekomendacja: (b) dla trwałych kawałków, przy czym odłupki dostają mniejsze kafle (64³ = 0,5 MB R16F zamiast 4 MB).
- **Materiał przełomu:** w `rock_material.glsl` liczymy „świeżość” = 1 − smoothstep(0, ε, odległość do płaszczyzny cięcia). Świeża powierzchnia dostaje jaśniejsze, nieutlenione albedo (bez patyny, porostów i ciemnych plam z wietrzenia), mniejszą wilgotność wtórną i ostrzejszą mikronormalną. Tekstura 3D pozostaje ciągła, tak jak na filmie.
- **Collider:** z SDF kawałka marching cubes na siatce 24–32³, potem convex hull (`ConvexPolyhedron`) albo `SharedShape::convex_decomposition` dla wklęsłych kawałków. Na CPU 1–5 ms jednorazowo, w wątku roboczym. Masa z liczby wokseli wewnątrz × gęstość granitu 2,7 t/m³.
- **Gdzie ciąć:** płaszczyzna styczna do powierzchni w punkcie uderzenia, przesunięta w głąb o grubość odłupka (∝ siła ciosu, ok. 1–5 cm), z normalną pochyloną o 10–30° od normalnej powierzchni. Duże głazy dzielimy tylko „klinem”, czyli płaszczyzną przez środek, gdy uderzenie trafia w istniejące pęknięcie (`joint cracks` z `rock_shape.glsl`). Te pęknięcia mamy już w kształtach.

**Koszt:** pomijalny na klatkę, ok. 0,2 ms GPU i kilka ms CPU w momencie pęknięcia. **Trudne:** budżet slotów atlasu, collider wklęsłych kawałków i wgniatanie piasku przez nowy kształt (`sand_contact` korzysta z naszych hulli, więc trzeba je odświeżyć).

### 3.5 Ogień: płomienie, żar, zwęglenie, światło

**Co widać:** płomienie to procedurowe „języki” z białożółtym rdzeniem i pomarańczowym brzegiem, z odrywającymi się strzępami. Flicker jest mocny i szybki (kształt zmienia się co ok. 0,25 s). Płomienie wyrastają z płonących fragmentów powierzchni. Na zwęglonej korze jest sieć świecących pęknięć, a po spaleniu czarny węgiel z białymi plamami popiołu. Mocna ciepła plama światła działa i w dzień. W nocy jest bloom i iskry. Dymu nie widać.

**Najpewniej:** rozwinięcie ogniska swash (`camp.wgsl`: sprite'y z fbm i rampą glow, `fire_light`, shader zwęglenia). Sprite'y płomieni są emitowane z płonących miejsc obiektu, materiał kory dostaje maskę żaru i węgla z pola stanu spalania, a światło to kilka punktów z migotaniem. Wolumetryki nie widać: płomienie z góry wyglądają jak sprite'y odchylone do tyłu, dokładnie jak w swash `camp_vertex`.

**U nas:**
1. **Płomienie = karty GPU** (append buffer + indirect draw). Każda karta jest cylindrycznie zwrócona do kamery i odchyla się, gdy patrzymy z góry (port `camp_vertex`). W fragment shaderze `camp_flames()` (fbm w górę, języki, odrywanie końców) i kolor z temperatury. Zamiast rampy swash można dać **LUT blackbody** (Planck, 800–1800 K → sRGB liniowe, 64 texele), skalowany radiancją ∝ T⁴ i ograniczony tak jak w swash (ok. 1/10 prawdziwej radiancji w nocy, `camp_daylit` w dzień). Blending addytywny w HDR.
2. **TAA:** płomienie nie mają sensownych motion vectors. Rysujemy je po TAA albo zapisujemy maskę „reactive” (historia mocno odcięta), inaczej będą się smużyć. Najprościej rysować je po resolve TAA, przed bloomem i tone mappingiem.
3. **Kolejność:** jak w swash, **po wodzie** z własnym testem głębokości sceny. Rysowane przed wodą były u nich załamywane i pochłaniane (zielona poświata). Odbicie w wodzie jako światło punktowe w shaderze wody.
4. **Żar i zwęglenie na powierzchniach:** materiał kory i drewna czyta stan spalania (3.6). char → albedo 0,015–0,045 i roughness 0,92 (port `rockMaterial.ts` char z „checks” w poprzek i wzdłuż włókien). ash (fuel ≈ 0) → szaro-biały 0,3 w plamach (fbm-próg), co daje „moro” z filmu. Ember emissive = blackbody(T) × maska pęknięć. Pęknięcia to krawędzie Voronoi rozciągnięte wzdłuż osi pnia plus linie pierścieni palmy, z mocnym oddychaniem (swash `camp_embers`). Emisja trafia do bloomu.
5. **Iskry:** GPU-cząstki emitowane z płonących texeli (balistyka, wypór, turbulencja curl-noise, chłodzenie blackbody, życie 1–3 s). Do ok. 2–5 tys., rysowane jako rozciągnięte wzdłuż prędkości.
6. **Światło bezpośrednie:** na płonący obiekt 1–3 wirtualne światła punktowe w centroidzie ważonym intensywnością, z migotaniem z trzech random walków swash. Globalnie do ok. 16–32 świateł, prosta lista z cullingiem kafelkowym w compute. Cienie od ognia: na start żadne (swash też nie ma). Później jedno najsilniejsze światło z kubiczną shadow map 6 × 256² (ok. 0,2–0,4 ms) albo screen-space contact shadows.
7. **Ogień w GI:** w `gi_radiance.comp` dodajemy emisję. Płonące obiekty i ziemia splatują radiancję do clipmapy (texel = suma mocy płomieni w kolumnie / pole). Istniejący gather sam rozniesie odbite ciepłe światło po piasku i skałach. Tanie (ok. 0,05 ms) i daje dokładnie tę „różową plamę” z filmu, plus odbicie od pobliskich skał.
8. **Dym (opcjonalnie, na filmie go nie ma):** miękkie cząstki z soft-depth fade, oświetlone słońcem i światłem ognia, w low-res (½ lub ¼). Ewentualnie froxele, jeśli kiedyś będą mgły. Na później.
9. **Dźwięk:** port `nature.ts` Fire (roar, crackles, pops, hiss), siła = suma płonącej powierzchni, pozycja = centroid.

**Koszt:** 2–5 tys. kart przy umiarkowanym overdraw to **0,3–0,8 ms**. Iskry ok. 0,05 ms, światła 0,1–0,2 ms, wstrzyknięcie do GI ok. 0,05 ms. **Trudne:** overdraw dużych ognisk z bliska (ograniczyć rozmiar i liczbę kart, LOD według odległości), wygląd w dzień (ekspozycja), TAA i bloom w nocy oraz spójność koloru płomienia, żaru i światła (ta sama LUT blackbody).

### 3.6 Rozprzestrzenianie ognia

**Co widać:**
- Stojący pień pali się **frontem w górę** od miejsca zapłonu.
- Leżący pień pali się wzdłuż osi.
- Ogień przechodzi na **suche** liście na ziemi i na suche frondy. Zielone krzewy i zielone frondy się nie palą.
- Spalone listki odpadają, płonąc, i zapalają ziemię.
- **Woda (swash) gasi**: mokry fragment pnia przestaje się palić, a suchy koniec pali się dalej.
- Za frontem zostaje węgiel z gasnącym żarem.

**Najpewniej:** stan spalania **na powierzchni obiektu** (parametryzacja pień: wzdłuż × dookoła) z regułą automatu komórkowego (temperatura, paliwo, wilgoć, próg zapłonu), kierunkowo wzmocniony w górę. Między obiektami jest jakiś zasięg zapłonu (odległość albo gorący punkt), a gaszenie jest powiązane z mapą wilgoci i wody swash.

**U nas:**
- **Stan na obiekt: „burn atlas”.** Kafel na palny obiekt w jednej teksturze RGBA16F (np. 2048² = 32 MB). Pień 64 (wzdłuż) × 16 (dookoła), frond 16 × 2, deska 16 × 4. Kanały: R = temperatura, G = paliwo, B = zwęglenie, A = wilgoć. Odwzorowanie pozycji: dla pnia (s, θ) wzdłuż krzywej osi, dla frondu t wzdłuż kręgosłupa.
- **Krok compute (10–20 Hz wystarczy):**
  `T += dt·(k_diff·∇²T + k_up·(T_poniżej − T)·[w górę] + Q_spalania − k_chł·(T − T_otoczenia) + Q_z_zewnątrz)`.
  - Zapłon, gdy `T > T_ign(wilgoć)` i `paliwo > 0`. Spalanie: `paliwo −= r·dt`, `Q_spalania ∝ r`, `zwęglenie += …`. Wilgoć najpierw musi odparować (pochłania ciepło).
  - Kierunkowość: transfer do texela powyżej ok. 3–5× większy niż w dół (konwekcja), więc front naturalnie idzie w górę pnia. Na leżącym pniu przewodzenie jest izotropowe i wolniejsze, tak jak na filmie.
  - Parametry na gatunek i stan: zielony frond ma wilgoć 0,6 (praktycznie niepalny), suchy frond 0,1 (paliwo szybkie, mało), pień palmy ma paliwo duże i wolne, deska jest pośrednia, suchy liść na ziemi to bardzo szybki zapłon i szybkie wypalenie.
- **Woda:** dla każdego texela pozycja świata → próbka naszej mapy wody, wilgoci i piany (głębokość > 0 albo świeżo zmoczony piasek) → wilgoć = 1, T → otoczenie. Dodatkowo puff pary (cząstki), gdy gasimy coś gorącego. Pływające płonące kawałki gasną przy pierwszym zanurzeniu (`water_forces` już wie, co jest pod wodą).
- **Między obiektami: gruba siatka ciepła w świecie.** 2D na domenie (np. 320² po 0,5 m, R16F) z wysokością warstwy albo 3D 64×32×64 tylko wokół aktywnego ognia. Płonące texele splatują ciepło (z przesunięciem w górę i z wiatrem), obiekty czytają siatkę jako `Q_z_zewnątrz`. Promieniowanie bliskie można przybliżyć rozmyciem siatki z jądrem ok. 1 m.
- **Ściółka na ziemi:** osobna mapa paliwa (suche liście, igliwie palmowe) na siatce domeny 0,25–0,5 m. Klasyczny automat komórkowy w stylu Rothermela-lite (szybkość ∝ paliwo × (1 − wilgoć) × f(wiatr, nachylenie)). Albo prościej: każdy suchy liść jest instancją z jednym texelem stanu.
- **Odpadanie:** texel frondu z paliwem 0 i dużym zwęgleniem → listek się odpina (3.2) i jako płonąca cząstka niesie ciepło do siatki w miejscu lądowania.
- **Emisja kart płomieni:** compute skanuje płonące texele (T > T_flame) i dopisuje karty (pozycja z parametryzacji, rozmiar ∝ T i paliwo, seed stały na texel, żeby karta nie migała przy każdym kroku).
- **Time-lapse:** film przyspiesza czas. U nas parametry (szybkość frontu rzędu 1–5 cm/s na pniu palmy, szybciej na suchych frondach, ok. 10–30 cm/s) dobierzemy pod grywalność, a nie pod realizm.

**Koszt:** kilkaset obiektów × 1 tys. texeli = mniej niż 0,5 M texeli przy 20 Hz, czyli **poniżej 0,05 ms**. Siatka świata poniżej 0,02 ms. **Trudne:**
- spójna parametryzacja powierzchni dla meshy z TreeGen (pień ok, ale gałęzie innych gatunków są trudniejsze, więc na start tylko palmy, deski, liście i ściółka);
- stabilność numeryczna i strojenie;
- synchronizacja CPU-GPU, gdy ogień ma wpływać na grę (np. przepalenie pnia → upadek drzewa). Potrzebny async readback małego bufora „zdarzeń” (pień przepalony w s = …), tak jak robimy z readbackiem terenu.

### 3.7 Krótko o „The Most Realistic Game”

Odłupek trzymany przy głazie zostawia **białe rysy** (napis „HELLO”, gwiazdka; ok. 96–108 s i 188 s; `B:\Saltbound_work\video_frames\realistic_rock\quad.jpg`). Najprościej zrobić to dekalem albo maską rys w przestrzeni obiektu kamienia: tekstura na instancję albo bufor punktów linii, które materiał skały czyta jako jaśniejsze, świeże rowki. Kamienia się tam nie łupie.

---

## 4. Rekomendowana kolejność

1. **Flora ze swash** (assety `refs/swash/public/assets/flora`, wiatr, LOD, impostory, kapsuły pni) w naszej domenie 160 m. Bez tego nie ma czego ścinać ani palić. Od razu decyzja: TreeGen (`flora.mjs` + Node) z dodatkowymi atrybutami (id frondu, t) czy własny generator palm w Rust. Rekomenduję własny generator dla palm, bo da pełną kontrolę nad parametryzacją pnia i frondów, a TreeGen zostaje dla reszty krzewów.
2. **Materiał drewna 3D i łupanie klocków** (walec ∩ płaszczyzny, collider wypukły). Najtańszy efekt „wow” i podstawa pod ścinanie i ognisko.
3. **Łupanie kamienia i odłupki** (cięcie SDF, rebake do atlasu, materiał świeżego przełomu, hull). Dobrze pasuje do istniejących kamieni i daje narzędzie do reszty.
4. **Ścinanie:** nacięcie z profilem, przełamanie, ciało Rapier z koroną, upadek, wióry, pniak.
5. **Frondy jako łańcuchy verlet z kolizją z gruntem i wodą** (dla obudzonych drzew).
6. **Ogień v1 = port ogniska swash** (karty płomieni, żar, iskry, `fire_light`, zwęglenie, dźwięk) plus **emisja do naszej GI** i lista świateł punktowych.
7. **Ogień v2 = stan spalania na obiektach i rozprzestrzenianie** (burn atlas, siatka ciepła, ściółka, gaszenie przez wodę, odpadanie płonących listków, przepalenie pnia → upadek).
8. Opcjonalnie: dym, cienie od ognia, rysy na kamieniach.

Szacunkowy budżet całości przy 1080p na RTX 5050 Laptop: flora 1–2 ms (z cieniami więcej), ogień 0,5–1 ms przy dużym pożarze, reszta (łupanie, frondy, symulacja ognia) poniżej 0,2 ms. Mieści się w 16,6 ms tylko wtedy, gdy obecne systemy (woda, piasek, GI) zostawiają co najmniej 3 ms zapasu. Trzeba to sprawdzić profilerem przed punktem 1.
