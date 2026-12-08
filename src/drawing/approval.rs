//! The approval drawing (0.16.0): what a customer signs off with an
//! offer. The general arrangement (three views in first angle with the
//! overall sizes and the pitch runs, ISO 128-30 and ISO 129-1), then the
//! assembly in isometric with balloons and the parts list. No cover, no
//! laser or bend list and no part sheets: those are the workshop's, and
//! the workshop dossier draws them from the same view.

use super::iso::Iso;
use super::{arrangement, assembly, lists, sheet, text, DrawingsExport, ListReport, Meta, Note};
use crate::dxf::Skipped;
use crate::pdf::{Doc, DocInfo};

pub struct Input<'a> {
    pub meta: &'a Meta,
    pub lang: text::Lang,
    pub rows: &'a [lists::Row],
    /// The assembly in isometric and the row of each of its objects.
    pub iso: Option<(&'a Iso, &'a [usize])>,
    /// The same parts moved apart (0.19.0), drawn after the assembly.
    pub exploded: Option<(&'a Iso, &'a [usize])>,
    pub plan: Option<&'a arrangement::Plan>,
    pub notes: Vec<Note>,
    pub skipped: Vec<Skipped>,
}

/// The rows a picture shows, each once.
fn shown_rows(iso: &Iso, owner_row: &[usize]) -> Vec<usize> {
    let mut rows: Vec<usize> = iso
        .owner
        .iter()
        .filter_map(|&o| owner_row.get(o).copied())
        .collect();
    rows.sort_unstable();
    rows.dedup();
    rows
}

/// Whether the exploded picture shows at least the rows the whole one does.
pub fn shows_as_much(apart: (&Iso, &[usize]), whole: (&Iso, &[usize])) -> bool {
    shown_rows(apart.0, apart.1).len() >= shown_rows(whole.0, whole.1).len()
}

pub fn write(input: Input) -> Result<DrawingsExport, String> {
    let Input {
        meta,
        lang,
        rows,
        iso,
        exploded,
        plan,
        notes,
        skipped,
    } = input;
    // The exploded view only where it names at least the parts the
    // assembly names: a stair's flights spread apart get too small.
    let exploded = exploded.filter(|&ex| iso.is_some_and(|whole| shows_as_much(ex, whole)));
    let bom = lists::bom_table_customer(rows, lang);
    let bom_notes = [lang.t("approval_note"), lang.t("approval_balloon_note")];
    let capacity = |paper: sheet::Paper| {
        let area = lists::table_box(paper, &bom_notes);
        lists::Table::capacity(area[3] - area[1])
    };
    let (a3_cap, a4_cap) = (capacity(sheet::Paper::A3), capacity(sheet::Paper::A4));
    let (overview_bom, bom_overflow) = if iso.is_some() {
        let mut r = bom.split(a3_cap, a4_cap);
        let first = r.remove(0);
        (Some(first), r)
    } else {
        (None, bom.split(a4_cap, a4_cap))
    };
    let arrangement_page = 0;
    let assembly_page = usize::from(plan.is_some());
    let exploded_pages = usize::from(exploded.is_some());
    let pages = assembly_page
        + if iso.is_some() {
            1 + exploded_pages + bom_overflow.len()
        } else {
            bom_overflow.len()
        };

    let title = lists::dossier_title(meta, lang);
    let mut doc = Doc::new(DocInfo {
        title,
        author: meta.owner.clone(),
        creator: format!("kubuz-data-exchange {}", env!("CARGO_PKG_VERSION")),
        date: meta.date.clone(),
        lang: lang.code().into(),
    });
    for paper in sheet::Paper::ALL {
        let (w, h) = paper.size();
        let form = sheet::frame_form(paper, lang, meta.logo.as_ref(), &meta.owner, &meta.address)?;
        doc.add_form(paper.form_name(), w, h, form);
    }
    for _ in 0..pages {
        doc.reserve_page();
    }

    let mut lists_report = Vec::new();
    let arrangement_report = plan.map(|plan| {
        let r = arrangement::sheet(&mut doc, arrangement_page, pages, meta, lang, plan);
        lists_report.push(ListReport {
            kind: "arrangement".into(),
            title: lang.t("arrangement_title").into(),
            page: arrangement_page,
            pages: 1,
        });
        r
    });

    let mut assembly_report = None;
    let mut assemblies = Vec::new();
    let row_group: Vec<usize> = rows.iter().map(|r| r.group).collect();
    match iso {
        Some((iso, owner_row)) => {
            let marked = shown_rows(iso, owner_row);
            let page = assembly::Page {
                caption: lang.t("assembly").into(),
                sub: String::new(),
                description: lang.t("assembly_title").into(),
                label: lang.t("assembly_title").into(),
                focus: None,
                marked,
                callouts: Vec::new(),
                row_group: &row_group,
                group_key: None,
                approval: true,
                floor: None,
            };
            let r = assembly::sheet(
                &mut doc,
                assembly_page,
                pages,
                meta,
                lang,
                rows,
                iso,
                owner_row,
                overview_bom.map(|r| (&bom, r)),
                &page,
            );
            assembly_report = Some(r.clone());
            assemblies.push(r);
            lists_report.push(ListReport {
                kind: "assembly".into(),
                title: lang.t("assembly_title").into(),
                page: assembly_page,
                pages: 1,
            });
            if let Some((ex, ex_owner)) = exploded {
                let page_no = assembly_page + 1;
                let page = assembly::Page {
                    caption: lang.t("exploded").into(),
                    sub: String::new(),
                    description: lang.t("exploded_title").into(),
                    label: lang.t("exploded_title").into(),
                    focus: None,
                    marked: shown_rows(ex, ex_owner),
                    callouts: Vec::new(),
                    row_group: &row_group,
                    group_key: None,
                    approval: true,
                    floor: None,
                };
                let r = assembly::sheet(
                    &mut doc, page_no, pages, meta, lang, rows, ex, ex_owner, None, &page,
                );
                assemblies.push(r);
                lists_report.push(ListReport {
                    kind: "exploded".into(),
                    title: lang.t("exploded_title").into(),
                    page: page_no,
                    pages: 1,
                });
            }
            let first_overflow = assembly_page + 1 + exploded_pages;
            for (k, r) in bom_overflow.iter().enumerate() {
                let page = first_overflow + k;
                let (mut c, _) = lists::begin(sheet::Paper::A4, lang, &bom_notes);
                let area = lists::table_box(sheet::Paper::A4, &bom_notes);
                bom.draw_across(&mut c, &mut doc, page, area, r.clone());
                lists::finish(
                    &mut doc,
                    page,
                    sheet::Paper::A4,
                    lang,
                    meta,
                    c,
                    lang.t("bom_title"),
                    "-",
                    pages,
                    &format!("{} {}", lang.t("bom_title"), k + 1),
                );
            }
            if !bom_overflow.is_empty() {
                lists_report.push(ListReport {
                    kind: "bom".into(),
                    title: lang.t("bom_title").into(),
                    page: first_overflow,
                    pages: bom_overflow.len(),
                });
            }
        }
        None => {
            let n = assembly::bom_only(&mut doc, assembly_page, pages, meta, lang, &bom);
            lists_report.push(ListReport {
                kind: "bom".into(),
                title: lang.t("bom_title").into(),
                page: assembly_page,
                pages: n,
            });
        }
    }
    debug_assert_eq!(doc.page_count(), pages);
    lists_report.sort_by_key(|l| l.page);
    for l in &lists_report {
        doc.add_outline(&[], &l.title, l.page);
    }
    Ok(DrawingsExport {
        pdf: doc.finish(),
        sheets: Vec::new(),
        skipped,
        lists: lists_report,
        assembly: assembly_report,
        assemblies,
        arrangement: arrangement_report,
        notes,
    })
}
