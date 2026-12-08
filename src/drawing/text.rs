//! The words on a sheet, in the dossier's language, and the way numbers
//! are written: millimetres to a tenth, degrees to a tenth, decimal comma
//! (ISO 129-1), no trailing zero.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Nl,
    En,
    Fr,
}

impl Lang {
    pub fn parse(code: &str) -> Result<Lang, String> {
        match code.trim().to_ascii_lowercase().as_str() {
            "" | "nl" => Ok(Lang::Nl),
            "en" => Ok(Lang::En),
            "fr" => Ok(Lang::Fr),
            other => Err(format!("language {other:?}: nl, en or fr")),
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Nl => "nl",
            Lang::En => "en",
            Lang::Fr => "fr",
        }
    }

    /// The label for `key`, one of the names below.
    pub fn t(self, key: &str) -> &'static str {
        let i = match self {
            Lang::Nl => 0,
            Lang::En => 1,
            Lang::Fr => 2,
        };
        for (k, v) in LABELS {
            if *k == key {
                return v[i];
            }
        }
        panic!("no label {key}")
    }
}

const LABELS: &[(&str, [&str; 3])] = &[
    ("owner", ["Eigenaar", "Legal owner", "Propriétaire"]),
    ("title", ["Titel", "Title", "Titre"]),
    ("id", ["Identificatienummer", "Identification number", "Numéro d'identification"]),
    ("created", ["Gemaakt door", "Created by", "Créé par"]),
    ("approved", ["Goedgekeurd", "Approved", "Approuvé"]),
    ("designer", ["Tekenaar", "Designer", "Dessinateur"]),
    ("design_date", ["Tekendatum", "Design date", "Date du dessin"]),
    ("approved_date", ["Datum goedkeuring", "Approved date", "Date d'approbation"]),
    ("size", ["Formaat", "Size", "Format"]),
    ("remarks", ["Opmerkingen", "Remarks", "Remarques"]),
    ("tb_blank", ["Afwikkeling", "Flat pattern", "Développé"]),
    ("tb_file", ["DXF", "DXF", "DXF"]),
    ("weight", ["Gewicht", "Weight", "Poids"]),
    ("extents", ["Afmetingen", "Extents", "Encombrement"]),
    (
        "property",
        [
            "Deze tekening is eigendom van {} en mag niet geheel of gedeeltelijk worden gekopieerd zonder voorafgaande schriftelijke toestemming van de eigenaar",
            "This drawing is property of {} and may not be copied in whole or in part without the prior written consent of the owner",
            "Ce dessin est la propriété de {} et ne peut être copié, en tout ou en partie, sans l'accord écrit préalable du propriétaire",
        ],
    ),
    ("section", ["DOORSNEDE", "SECTION", "COUPE"]),
    (
        "chain_note",
        [
            "Kettingmaten vanaf de rand: aanslagmaten per plooilijn, gaten op hartlijn.",
            "Chain dimensions from the edge: back-gauge per bend line, holes on centre.",
            "Cotes en chaîne depuis le bord : butée par ligne de pli, trous à l'axe.",
        ],
    ),
    (
        "section_note",
        [
            "Doorsnedes: buitenmaten tot het theoretische snijpunt van de buitenvlakken; 90° niet aangeduid.",
            "Sections: outside dimensions to the theoretical intersection of the outer faces; 90° not marked.",
            "Coupes : cotes extérieures jusqu'à l'intersection théorique des faces extérieures ; 90° non coté.",
        ],
    ),
    ("date", ["Datum", "Date of issue", "Date d'émission"]),
    ("material", ["Materiaal", "Material", "Matériau"]),
    ("thickness", ["Dikte", "Thickness", "Épaisseur"]),
    ("quantity", ["Aantal", "Quantity", "Quantité"]),
    ("doctype", ["Documenttype", "Document type", "Type de document"]),
    ("detail", ["Stuktekening", "Detail drawing", "Dessin de définition"]),
    ("status", ["Status", "Document status", "Statut"]),
    ("revision", ["Revisie", "Revision", "Révision"]),
    ("scale", ["Schaal", "Scale", "Échelle"]),
    ("sheet", ["Blad", "Sheet", "Feuille"]),
    ("format", ["Formaat", "Paper size", "Format"]),
    ("tolerances", ["Algemene toleranties", "General tolerances", "Tolérances générales"]),
    ("projection", ["Projectiemethode", "Projection method", "Méthode de projection"]),
    ("blank", ["Afwikkeling L × B", "Flat pattern L × W", "Développé L × l"]),
    ("folded_size", ["Geplooid L × B × H", "Folded L × W × H", "Plié L × l × H"]),
    ("flat", ["AFWIKKELING", "FLAT PATTERN", "DÉVELOPPÉ"]),
    (
        "flat_sub",
        [
            "gezien vanaf de buitenzijde (zichtzijde)",
            "seen from the outside (show side)",
            "vu de l'extérieur (face visible)",
        ],
    ),
    ("bend", ["Plooi", "Bend", "Pli"]),
    ("angle", ["Hoek", "Angle", "Angle"]),
    ("direction", ["Richting", "Direction", "Sens"]),
    ("inside_r", ["R binnen", "Inside R", "R intérieur"]),
    ("allowance", ["Toeslag", "Allowance", "Allongement"]),
    ("step", ["Stap", "Step", "Étape"]),
    (
        "bend_order_planned",
        [
            "Stap = voorgestelde plooivolgorde; de plooier beslist.",
            "Step = proposed bend order; the bender decides.",
            "Étape = ordre de pliage proposé ; le plieur décide.",
        ],
    ),
    (
        "bend_order_manual",
        [
            "Plooivolgorde: door de plooier.",
            "Bend order: by the bender.",
            "Ordre de pliage : par le plieur.",
        ],
    ),
    (
        "see_parts_list",
        ["zie stuklijst", "see parts list", "voir nomenclature"],
    ),
    ("up", ["OP", "UP", "HAUT"]),
    ("down", ["NEER", "DOWN", "BAS"]),
    ("mm", ["Maten in mm", "Dimensions in mm", "Cotes en mm"]),
    ("cc", ["h.o.h.", "c/c", "entraxe"]),
    ("deburr", ["Kanten ontbraamd", "Edges deburred", "Arêtes ébavurées"]),
    (
        "bend_note",
        [
            "Plooihoek = afwijking t.o.v. vlak. OP = naar de kijker toe, NEER = van de kijker af.",
            "Bend angle = deviation from flat. UP = towards the viewer, DOWN = away from the viewer.",
            "Angle de pli = écart par rapport au plat. HAUT = vers l'observateur, BAS = à l'opposé.",
        ],
    ),
    (
        "dim_note",
        [
            "Lopende maten vanaf de hoek linksonder.",
            "Running dimensions from the lower-left corner.",
            "Cotes cumulées depuis le coin inférieur gauche.",
        ],
    ),
    (
        "minor_note",
        [
            "Ontlastingen, inkepingen en kleine rondingen: niet bemaat, volgens DXF.",
            "Reliefs, notches and small rounds: not dimensioned, per DXF.",
            "Dégagements, encoches et petits arrondis : non cotés, selon DXF.",
        ],
    ),
    (
        "mill_note",
        [
            "Frezingen: DXF-laag MILL (buitenzijde) en MILL_BACK (binnenzijde), niet snijden.",
            "Milling: DXF layers MILL (outer side) and MILL_BACK (inner side), not cut.",
            "Fraisages : calques DXF MILL (face extérieure) et MILL_BACK (face intérieure), ne pas découper.",
        ],
    ),
    (
        "mill_countersink",
        [
            "{n} × verzinking ⌀{d} × {a}°, {side}",
            "{n} × countersink ⌀{d} × {a}°, {side}",
            "{n} × fraisure ⌀{d} × {a}°, {side}",
        ],
    ),
    (
        "mill_pocket",
        [
            "{n} × kamer of blind gat, diepte {depth}, {side}",
            "{n} × pocket or blind hole, depth {depth}, {side}",
            "{n} × poche ou trou borgne, profondeur {depth}, {side}",
        ],
    ),
    ("side_outer", ["buitenzijde", "outer side", "face extérieure"]),
    ("side_inner", ["binnenzijde", "inner side", "face intérieure"]),
    (
        "curve_note",
        [
            "Vrije vorm: alleen eind- en uiterste punten bemaat, verloop volgens DXF.",
            "Free-form contour: only its ends and extreme points are dimensioned, shape per DXF.",
            "Contour libre : seuls les extrémités et points extrêmes sont cotés, forme selon DXF.",
        ],
    ),
    ("size", ["Afmeting", "Size", "Encombrement"]),
    ("view", ["AANZICHT", "VIEW", "VUE"]),
    (
        "outside_note",
        [
            "Buitenmaten, lopend vanaf de hoek linksonder van elk aanzicht.",
            "Outside dimensions, running from the lower-left corner of each view.",
            "Cotes extérieures, cumulées depuis le coin inférieur gauche de chaque vue.",
        ],
    ),
    (
        "bar_note",
        [
            "Lengte over de lange punten. Zaaghoek t.o.v. de lengte en t.o.v. haaks. Gaten vanaf de linker kopse kant.",
            "Length over the long points. Saw angle to the length and to square. Holes from the left end.",
            "Longueur aux pointes longues. Angle de coupe par rapport à la longueur et à l'équerre. Trous depuis l'extrémité gauche.",
        ],
    ),
    ("bar_flat", ["Platstaal", "Flat bar", "Plat"]),
    ("bar_square", ["Vierkant staal", "Square bar", "Carré"]),
    ("bar_round", ["Rond staal", "Round bar", "Rond"]),
    ("bar_tube", ["Buis", "Tube", "Tube"]),
    ("bar_box", ["Koker", "Hollow section", "Tube carré"]),
    ("bar_angle", ["Hoekstaal", "Angle", "Cornière"]),
    ("bar_channel", ["U-profiel", "Channel", "Profilé U"]),
    ("bar_section", ["Profiel", "Section", "Profilé"]),
    ("bar_length", ["L", "L", "L"]),
    ("stair_treads", ["Treden", "Treads", "Marches"]),
    ("stair_rise", ["optrede", "rise", "hauteur de marche"]),
    ("stair_going", ["aantrede", "going", "giron"]),
    ("stair_pitch", ["hellingshoek", "pitch", "pente"]),
    ("stair_step", ["staplengte", "step length", "pas"]),
    ("stair_tread", ["trede", "tread", "marche"]),
    (
        "stair_note",
        [
            "Treden genummerd van onder naar boven langs de looplijn (DIN 18065). Optrede bovenkant tot bovenkant, aantrede neus tot neus.",
            "Treads numbered from the bottom along the walking line (DIN 18065). Rise top to top, going nosing to nosing.",
            "Marches numérotées du bas le long de la ligne de foulée (DIN 18065). Hauteur dessus à dessus, giron nez à nez.",
        ],
    ),
    (
        "radius_note",
        ["Binnenradius plooien", "Inside bend radius", "Rayon intérieur des plis"],
    ),
    (
        "angle_note",
        [
            "Plooihoek = afwijking t.o.v. vlak; 90° niet aangeduid. OP = naar de buitenhuid toe.",
            "Bend angle = deviation from flat; 90° not marked. UP = towards the outer skin.",
            "Angle de pli = écart par rapport au plat ; 90° non coté. HAUT = vers la peau extérieure.",
        ],
    ),
    (
        "minor_note_folded",
        [
            "Ontlastingen en inkepingen aan de plooien: niet bemaat, volgens afwikkeling.",
            "Bend reliefs and notches: not dimensioned, per flat pattern.",
            "Dégagements et encoches aux plis : non cotés, selon le développé.",
        ],
    ),
    ("dossier", ["Tekeningendossier", "Drawing dossier", "Dossier de dessins"]),
    ("cover", ["VOORBLAD", "COVER SHEET", "PAGE DE GARDE"]),
    ("cover_title", ["Voorblad", "Cover sheet", "Page de garde"]),
    ("assembly", ["SAMENSTELLING", "ASSEMBLY", "ENSEMBLE"]),
    ("sub_assembly", ["DEELSAMENSTELLING", "SUB-ASSEMBLY", "SOUS-ENSEMBLE"]),
    ("sub_assembly_title", ["Deelsamenstelling", "Sub-assembly", "Sous-ensemble"]),
    ("sub_assemblies", ["Deelsamenstellingen", "Sub-assemblies", "Sous-ensembles"]),
    ("detail_view", ["DETAIL", "DETAIL", "DÉTAIL"]),
    ("callout_sheet", ["blad {}", "sheet {}", "feuille {}"]),
    (
        "overview_note",
        [
            "Positienummers op de deelsamenstellingen; elke naam linkt naar zijn blad.",
            "Item numbers on the sub-assembly sheets; every name links to its sheet.",
            "Repères sur les sous-ensembles ; chaque nom renvoie à sa feuille.",
        ],
    ),
    ("exploded", ["EXPLOSIETEKENING", "EXPLODED VIEW", "VUE ÉCLATÉE"]),
    ("exploded_title", ["Explosietekening", "Exploded view", "Vue éclatée"]),
    ("assembly_title", ["Samenstelling en stuklijst", "Assembly and parts list", "Ensemble et nomenclature"]),
    ("bom", ["STUKLIJST", "PARTS LIST", "NOMENCLATURE"]),
    ("arrangement", ["SAMENSTELLINGSTEKENING", "GENERAL ARRANGEMENT", "PLAN D'ENSEMBLE"]),
    ("arrangement_title", ["Samenstellingstekening", "General arrangement drawing", "Plan d'ensemble"]),
    (
        "arrangement_note",
        [
            "Eerste-hoek projectie (ISO 128-30). Maten in mm, steek hart op hart.",
            "First angle projection (ISO 128-30). Dimensions in mm, pitch centre to centre.",
            "Projection du premier dièdre (ISO 128-30). Cotes en mm, pas d'entraxe.",
        ],
    ),
    ("bom_title", ["Stuklijst", "Parts list", "Nomenclature"]),
    ("laser_title", ["Laserlijst", "Laser list", "Liste laser"]),
    ("bend_title", ["Plooilijst", "Bend list", "Liste de pliage"]),
    ("continued", ["vervolg", "continued", "suite"]),
    ("contents", ["Inhoud", "Contents", "Contenu"]),
    ("pos", ["Pos", "Pos", "Pos"]),
    ("part", ["Stuk", "Part", "Pièce"]),
    ("name", ["Benaming", "Description", "Désignation"]),
    ("number", ["Tekeningnummer", "Drawing number", "Numéro de dessin"]),
    ("customer", ["Klant", "Customer", "Client"]),
    ("parts_total", ["Stuks in totaal", "Parts in total", "Pièces au total"]),
    ("unique_parts", ["Unieke stukken", "Unique parts", "Pièces uniques"]),
    ("total_weight", ["Totaal gewicht", "Total weight", "Poids total"]),
    ("unweighed_short", ["zonder {} st.", "without {} pcs", "sans {} pcs"]),
    ("unweighed", ["{} st. zonder gewicht niet meegeteld", "{} pcs without weight not counted", "{} pcs sans poids non comptées"]),
    ("total", ["Totaal", "Total", "Total"]),
    ("cut_length", ["Snijlengte", "Cut length", "Long. de coupe"]),
    ("holes", ["Gaten", "Holes", "Trous"]),
    ("area", ["Opp. dm²", "Area dm²", "Surface dm²"]),
    ("per_piece", ["kg/stuk", "kg each", "kg/pièce"]),
    ("kg_total", ["kg totaal", "kg total", "kg total"]),
    ("bend_length", ["Plooilengte", "Bend length", "Longueur de pli"]),
    ("bends", ["Plooien", "Bends", "Plis"]),
    ("bends_total", ["plooien in totaal", "bends in total", "plis au total"]),
    ("tool", ["Gereedschap", "Tool", "Outil"]),
    ("pieces", ["stuks", "pcs", "pièces"]),
    ("positions", ["posities", "positions", "positions"]),
    ("mirror_of", ["Spiegelbeeld van pos {}", "Mirror image of pos {}", "Image miroir de la pos {}"]),
    ("route_laser", ["Laser", "Laser", "Laser"]),
    ("route_bend", ["Laser + plooien", "Laser + bending", "Laser + pliage"]),
    ("route", ["Route", "Route", "Gamme"]),
    ("folded_part", ["Geplooid stuk", "Folded part", "Pièce pliée"]),
    (
        "stair_arrival_assumed",
        [
            "aankomst aangenomen één optrede boven trede {}",
            "arrival taken one rise above tread {}",
            "arrivée prise une hauteur de marche au-dessus de la marche {}",
        ],
    ),
    (
        "stair_storey",
        [
            "Verdiepingshoogte (vloer tot aankomst):",
            "Floor-to-floor height (floor to arrival):",
            "Hauteur d'étage (sol à l'arrivée) :",
        ],
    ),
    ("route_bought", ["Aankoop", "Bought", "Achat"]),
    ("route_bar", ["Zagen", "Saw", "Scier"]),
    ("route_plate", ["Plaat", "Plate", "Tôle"]),
    ("through", ["door", "through", "traversant"]),
    ("gon_6", ["zeshoek", "hexagon", "hexagone"]),
    ("gon_8", ["achthoek", "octagon", "octogone"]),
    ("gon_n", ["{n}-hoek", "{n}-gon", "polygone à {n} côtés"]),
    ("across_flats", ["SW", "AF", "sur plats"]),
    ("depth", ["diep", "deep", "prof."]),
    ("route_other", ["Overig", "Other", "Autre"]),
    ("plate", ["Plaat", "Plate", "Tôle"]),
    ("bought_parts", ["Aankoopdelen", "Bought parts", "Pièces achetées"]),
    (
        "fixings",
        [
            "Bevestigingsmateriaal (aankoop)",
            "Fixings (bought)",
            "Fixations (achat)",
        ],
    ),
    (
        "order_note",
        [
            "Stuktekeningen in productievolgorde: eerst enkel laser, dan laser en plooien; daarbinnen per materiaal en dikte.",
            "Detail drawings in production order: laser only first, then laser and bending; within that by material and thickness.",
            "Dessins de définition dans l'ordre de production : laser seul d'abord, puis laser et pliage ; ensuite par matériau et épaisseur.",
        ],
    ),
    (
        "approval_note",
        [
            "Ter goedkeuring. Controleer de maten en de uitvoering; na uw akkoord tekenen we elk stuk voor de werkplaats.",
            "For approval. Check the dimensions and the design; once approved we draw every part for the workshop.",
            "Pour approbation. Vérifiez les cotes et l'exécution ; après votre accord nous dessinons chaque pièce pour l'atelier.",
        ],
    ),
    (
        "approval_balloon_note",
        [
            "Positienummers volgens de stuklijst.",
            "Item numbers as in the parts list.",
            "Repères selon la nomenclature.",
        ],
    ),
    (
        "balloon_note",
        [
            "Positienummers volgens de stuklijst; elke rij linkt naar het blad van het stuk.",
            "Item numbers as in the parts list; every row links to the part's sheet.",
            "Repères selon la nomenclature ; chaque ligne renvoie à la feuille de la pièce.",
        ],
    ),
    (
        "laser_note",
        [
            "Per materiaal en dikte. Afwikkeling L × B gezien vanaf de zichtzijde; snijlengte = omtrek + gaten; oppervlak netto.",
            "Per material and thickness. Flat pattern L × W seen from the show side; cut length = outline + holes; net area.",
            "Par matériau et épaisseur. Développé L × l vu de la face visible ; longueur de coupe = contour + trous ; surface nette.",
        ],
    ),
    (
        "bend_list_note",
        [
            "Per dikte en binnenradius (gereedschap). Hoek = afwijking t.o.v. vlak; OP = naar de zichtzijde; plooilengte langs de plooilijn.",
            "Per thickness and inside radius (tooling). Angle = deviation from flat; UP = towards the show side; bend length along the bend line.",
            "Par épaisseur et rayon intérieur (outillage). Angle = écart par rapport au plat ; HAUT = vers la face visible ; longueur le long du pli.",
        ],
    ),
    ("page_of", ["blad", "sheet", "feuille"]),
    ("pages_range", ["bladen", "sheets", "feuilles"]),

    ("details", ["Stuktekeningen", "Detail drawings", "Dessins de définition"]),
];

/// A length in mm to a tenth, decimal comma, no trailing zero: `1000`,
/// `1001,6`, `0,5`. Never `-0`.
/// A name as the drawings write it: a times sign between two numbers with
/// a space on each side (`60x100`, `60×100` become `60 × 100`).
pub fn times(name: &str) -> String {
    let c: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 8);
    let mut i = 0;
    while i < c.len() {
        if c[i] == 'x' || c[i] == 'X' || c[i] == '×' {
            let before = out.trim_end().chars().last();
            let mut j = i + 1;
            while j < c.len() && c[j] == ' ' {
                j += 1;
            }
            let after = c.get(j).copied();
            let digit = |ch: Option<char>| ch.is_some_and(|ch| ch.is_ascii_digit());
            if digit(before) && digit(after) {
                let t = out.trim_end().len();
                out.truncate(t);
                out.push_str(" × ");
                i = j;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

pub fn mm(v: f64) -> String {
    tenth(v)
}

/// A length in mm to a hundredth, for a pitch that adds up over a field:
/// `33,33`, `40`.
pub fn mm_fine(v: f64) -> String {
    let t = (v * 100.0).round() as i64;
    if t % 10 == 0 {
        return tenth(v);
    }
    let (sign, t) = if t < 0 { ("-", -t) } else { ("", t) };
    format!("{sign}{},{:02}", t / 100, t % 100)
}

/// An angle in degrees to a tenth with the degree sign: `90°`, `45,5°`.
pub fn deg(v: f64) -> String {
    format!("{}°", tenth(v))
}

fn tenth(v: f64) -> String {
    let t = (v * 10.0).round() as i64;
    let (sign, t) = if t < 0 { ("-", -t) } else { ("", t) };
    if t % 10 == 0 {
        format!("{sign}{}", t / 10)
    } else {
        format!("{sign}{},{}", t / 10, t % 10)
    }
}

/// The ISO 5455 scale as written: `1:5`, `2:1`.
pub fn scale(s: f64) -> String {
    if s >= 1.0 {
        format!("{}:1", (s).round() as i64)
    } else {
        format!("1:{}", (1.0 / s).round() as i64)
    }
}

/// Material names the models write in English, in the sheet's language.
/// Whole names first, then a known lead word with what follows (a grade,
/// a class): a name not in the table is kept as written.
const MATERIALS: &[(&str, [&str; 3])] = &[
    (
        "Steel, galvanised",
        ["Staal, verzinkt", "Steel, galvanised", "Acier galvanisé"],
    ),
    (
        "Steel, coated",
        ["Staal, gecoat", "Steel, coated", "Acier revêtu"],
    ),
    (
        "Galvanised steel pipe",
        [
            "Verzinkte stalen buis",
            "Galvanised steel pipe",
            "Tube acier galvanisé",
        ],
    ),
    (
        "Aluminium composite",
        [
            "Aluminium sandwichpaneel",
            "Aluminium composite",
            "Panneau composite aluminium",
        ],
    ),
    (
        "Thermally modified timber",
        [
            "Thermisch gemodificeerd hout",
            "Thermally modified timber",
            "Bois thermo-modifié",
        ],
    ),
    (
        "Oak veneer MDF",
        ["MDF met eikenfineer", "Oak veneer MDF", "MDF plaqué chêne"],
    ),
    (
        "Walnut veneer MDF",
        [
            "MDF met notenfineer",
            "Walnut veneer MDF",
            "MDF plaqué noyer",
        ],
    ),
    (
        "White melamine",
        ["Witte melamine", "White melamine", "Mélaminé blanc"],
    ),
    (
        "Valchromat black",
        ["Valchromat zwart", "Valchromat black", "Valchromat noir"],
    ),
    (
        "Birch plywood",
        ["Berken multiplex", "Birch plywood", "Contreplaqué bouleau"],
    ),
    ("Bamboo", ["Bamboe", "Bamboo", "Bambou"]),
    (
        "Toughened glass",
        ["Gehard glas", "Toughened glass", "Verre trempé"],
    ),
    (
        "Laminated safety glass",
        [
            "Gelaagd veiligheidsglas",
            "Laminated safety glass",
            "Verre feuilleté de sécurité",
        ],
    ),
    (
        "Laminated glass",
        ["Gelaagd glas", "Laminated glass", "Verre feuilleté"],
    ),
    (
        "Solar panel, glass-glass",
        [
            "Zonnepaneel glas-glas",
            "Solar panel, glass-glass",
            "Panneau solaire verre-verre",
        ],
    ),
    ("Floor deck", ["Vloerplaat", "Floor deck", "Plancher"]),
    ("Grating", ["Rooster", "Grating", "Caillebotis"]),
    ("Charger", ["Laadpaal", "Charger", "Borne de recharge"]),
    ("LED spot", ["LED-spot", "LED spot", "Spot LED"]),
    ("Multiplex", ["Multiplex", "Plywood", "Contreplaqué"]),
    ("Wood", ["Hout", "Wood", "Bois"]),
    ("Chipboard", ["Spaanplaat", "Chipboard", "Aggloméré"]),
];
const MATERIAL_LEADS: &[(&str, [&str; 3])] = &[("Concrete", ["Beton", "Concrete", "Béton"])];
const MATERIAL_TAILS: &[(&str, [&str; 3])] = &[(
    ", hot-dip galvanised",
    [
        ", thermisch verzinkt",
        ", hot-dip galvanised",
        ", galvanisé à chaud",
    ],
)];

/// A material's name in `lang`.
pub fn material(name: &str, lang: Lang) -> String {
    let i = match lang {
        Lang::Nl => 0,
        Lang::En => 1,
        Lang::Fr => 2,
    };
    if let Some((_, t)) = MATERIALS.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
        return t[i].to_string();
    }
    for (k, t) in MATERIAL_LEADS {
        if let Some(rest) = name.strip_prefix(k) {
            if rest.starts_with(' ') {
                return format!("{}{rest}", t[i]);
            }
        }
    }
    for (k, t) in MATERIAL_TAILS {
        if let Some(head) = name.strip_suffix(k) {
            return format!("{head}{}", t[i]);
        }
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_round_to_a_tenth_with_a_decimal_comma() {
        assert_eq!(mm(1000.0), "1000");
        assert_eq!(mm(1001.6493), "1001,6");
        assert_eq!(mm(45.546_546), "45,5");
        assert_eq!(mm(36.0), "36");
        assert_eq!(mm(0.04), "0");
        assert_eq!(mm(-0.04), "0");
        assert_eq!(deg(90.0), "90°");
        assert_eq!(deg(135.04), "135°");
        assert_eq!(scale(0.2), "1:5");
        assert_eq!(scale(2.0), "2:1");
    }

    #[test]
    fn every_label_exists_in_every_language() {
        for (k, _) in LABELS {
            for l in [Lang::Nl, Lang::En, Lang::Fr] {
                assert!(!l.t(k).is_empty());
            }
        }
        assert_eq!(Lang::parse("").unwrap().code(), "nl");
        assert!(Lang::parse("de").is_err());
    }

    #[test]
    fn material_names_read_in_the_sheets_language() {
        assert_eq!(material("Steel, galvanised", Lang::Nl), "Staal, verzinkt");
        assert_eq!(material("Concrete C25/30", Lang::Fr), "Béton C25/30");
        assert_eq!(
            material("S235JR, hot-dip galvanised", Lang::Nl),
            "S235JR, thermisch verzinkt"
        );
        assert_eq!(material("S355J2", Lang::Nl), "S355J2");
    }
}
