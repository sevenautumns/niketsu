//! A name too long for its row, cut so that it shows as cut. Every list of
//! the TUI cuts a name here, and so the same way: the start of the name
//! that fits, a space, so that the dots do not crowd it, and core's
//! [`CUT_NAME_END`].

use niketsu_core::ui::CUT_NAME_END;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use crate::theme::CURSOR;

/// The cells a cut name leaves free behind its ending where the row ends
/// after it, so that the dots touch neither the frame nor what follows.
const FREE: usize = 1;

/// How many cells `text` takes on the screen.
pub(crate) fn cells(text: &str) -> usize {
    textwrap::core::display_width(text)
}

/// The start of `text` that is no wider than `width` cells.
fn head(text: &str, width: usize) -> &str {
    let mut used = 0;
    for (index, char) in text.char_indices() {
        used += cells(char.encode_utf8(&mut [0; 4]));
        if used > width {
            return &text[..index];
        }
    }
    text
}

/// The start of `line` that is no wider than `width` cells, its spans kept.
fn take(line: &Line<'_>, width: usize) -> Vec<Span<'static>> {
    let mut used = 0;
    let mut kept = Vec::new();
    for span in &line.spans {
        let content = head(&span.content, width - used);
        used += cells(content);
        kept.push(Span::styled(content.to_string(), span.style));
        if content.len() < span.content.len() {
            break;
        }
    }
    kept
}

/// The cells a row of a list drawn in `rows` has for a name: those
/// behind the column of the cursor.
pub(crate) fn behind_cursor(rows: Rect) -> usize {
    usize::from(rows.width).saturating_sub(cells(CURSOR))
}

/// `line`, a name, in at most `width` cells of a row that ends after it:
/// whole where it fits, else cut, with a cell free behind its ending.
pub(crate) fn fit(line: Line<'_>, width: usize) -> Line<'_> {
    cut(line, width, FREE)
}

/// `line`, a name, in at most `width` cells, where what follows it keeps
/// a distance of its own: whole where it fits, else cut to all of `width`.
pub(crate) fn fit_before(line: Line<'_>, width: usize) -> Line<'_> {
    cut(line, width, 0)
}

/// `line` whole where it fits into `width` cells; else the start of it
/// that fits before a space, [`CUT_NAME_END`] and `free` cells, without
/// spaces of its own at its end, so that the gap before the dots is one
/// cell and never two. The ending takes the style of what it follows,
/// but an underline. A width too small for a letter and the ending takes
/// what fits of the name.
fn cut(line: Line<'_>, width: usize, free: usize) -> Line<'_> {
    if line.width() <= width {
        return line;
    }
    let ending = format!(" {CUT_NAME_END}");
    let mut kept = take(&line, width.saturating_sub(cells(&ending) + free));
    while let Some(last) = kept.last_mut() {
        match last.content.trim_end() {
            "" => drop(kept.pop()),
            trimmed => {
                last.content = trimmed.to_string().into();
                break;
            }
        }
    }
    let Some(last) = kept.last() else {
        return Line::from(take(&line, width)).style(line.style);
    };
    let style = last.style.remove_modifier(Modifier::UNDERLINED);
    kept.push(Span::styled(ending, style));
    Line::from(kept).style(line.style)
}

#[cfg(test)]
mod tests {
    use ratatui::style::Style;

    use super::*;

    fn fitted(name: &str, width: usize) -> String {
        fit(Line::from(name), width).to_string()
    }

    #[test]
    fn a_name_that_fits_is_whole() {
        assert_eq!(fitted("short", 40), "short");
        assert_eq!(fitted("short", 5), "short");
        assert_eq!(fit_before(Line::from("short"), 5).to_string(), "short");
    }

    #[test]
    fn a_cut_name_ends_in_one_space_and_the_dots_with_a_cell_free_behind_them() {
        let long = "a name that is much too long for its row.mkv";
        assert_eq!(fitted(long, 17), "a name that is …");
        // the space the cut falls behind is not a second one
        assert_eq!(fitted(long, 18), "a name that is …");
        assert_eq!(fitted(long, 19), "a name that is m …");
        assert!(!fitted(long, 10).contains("  "));
        // where something keeps its distance after it, the cut takes all
        let before = fit_before(Line::from(long), 18).to_string();
        assert_eq!(before, "a name that is m …");
    }

    #[test]
    fn a_name_is_cut_by_what_it_takes_on_the_screen() {
        // a wide character takes two cells, an accented one a single one
        assert_eq!(fitted("映画の夜.mkv", 7), "映画 …");
        assert_eq!(fitted("映画の夜.mkv", 6), "映 …");
        assert_eq!(fitted("Señorita", 7), "Seño …");
    }

    #[test]
    fn a_width_too_small_for_a_letter_and_the_dots_takes_the_name_alone() {
        assert_eq!(fitted("short", 3), "sho");
        assert_eq!(fitted("short", 0), "");
        assert_eq!(fitted("映画", 3), "映");
    }

    #[test]
    fn a_cut_keeps_the_styles_of_the_name_and_underlines_no_dots() {
        let hit = Style::default().add_modifier(Modifier::UNDERLINED);
        let line = Line::from(vec![Span::raw("ab"), Span::styled("cdefgh", hit)]);
        let cut = fit(line, 7);
        assert_eq!(cut.to_string(), "abcd …");
        assert_eq!(cut.spans[1].style, hit);
        let dots = cut.spans.last().expect("the ending");
        assert!(!dots.style.add_modifier.contains(Modifier::UNDERLINED));
    }
}
