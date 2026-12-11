//! Single Page path characterisation snapshots (`build_visual_rows`).

use super::{Scenario, assert_snapshot, page_snapshot};

#[test]
fn page_rows_select_subtree() {
    assert_snapshot(
        &page_snapshot(Scenario::SelectSubtree),
        r#"cursor=Some((1, 0))
00 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..8] "Root Ref"
01 Content d1 l0 code=- table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] "Code"
02 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] ""
03 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
04 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] ""
05 Content d1 l4 code=- table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] "After code"
06 Content d2 l0 code=- table=- quote=Quote sel=1 coll=0 conn=[] img=[] spans=[] "> Quote text"
07 Content d3 l0 code=- table=- quote=Attribution sel=1 coll=0 conn=[] img=[] spans=[] "-- Author"
08 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
09 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
10 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
11 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
12 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
13 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
14 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
15 Content d1 l2 code=- table=Body quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
16 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
17 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
18 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
19 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
20 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
21 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
22 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
23 HeadingSeparator d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "============================================"
24 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
25 HeadingSeparator d1 l1 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "-------"
26 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
27 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
"#,
    );
}

#[test]
fn page_rows_table_row_selection() {
    assert_snapshot(
        &page_snapshot(Scenario::TableRowSelection),
        r#"cursor=Some((15, 0))
00 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..8] "Root Ref"
01 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Code"
02 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
03 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
04 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
05 Content d1 l4 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "After code"
06 Content d2 l0 code=- table=- quote=Quote sel=0 coll=0 conn=[] img=[] spans=[] "> Quote text"
07 Content d3 l0 code=- table=- quote=Attribution sel=0 coll=0 conn=[] img=[] spans=[] "-- Author"
08 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
09 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
10 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
11 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
12 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
13 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
14 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
15 Content d1 l2 code=- table=Body quote=None sel=1 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
16 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
17 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
18 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
19 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
20 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
21 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
22 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
23 HeadingSeparator d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "============================================"
24 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
25 HeadingSeparator d1 l1 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "-------"
26 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
27 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
"#,
    );
}

#[test]
fn page_rows_edit_nested() {
    assert_snapshot(
        &page_snapshot(Scenario::EditNested),
        r#"cursor=Some((7, 0))
00 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..8] "Root Ref"
01 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[C0] img=[] spans=[] "Code"
02 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] ""
03 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
04 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] ""
05 Content d1 l4 code=- table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] "After code"
06 Content d2 l0 code=- table=- quote=Quote sel=0 coll=0 conn=[C2] img=[] spans=[] "> Quote text"
07 Content d3 l0 code=- table=- quote=None sel=0 coll=0 conn=[C4] img=[] spans=[] "-- Author"
08 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
09 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
10 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
11 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
12 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
13 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
14 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
15 Content d1 l2 code=- table=Body quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
16 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
17 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
18 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
19 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
20 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
21 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
22 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
23 HeadingSeparator d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "============================================"
24 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
25 HeadingSeparator d1 l1 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "-------"
26 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
27 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
"#,
    );
}
