//! Journal stream path characterisation snapshots (`build_stream_content_rows`).

use super::{Scenario, assert_snapshot, stream_snapshot};

#[test]
fn stream_rows_select_subtree() {
    assert_snapshot(
        &stream_snapshot(Scenario::SelectSubtree),
        r#"cursor=Some((2, 0))
00 DateHeader "── 2025-12-21 ──"
01 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..8] "Root Ref"
02 Content d1 l0 code=- table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] "Code"
03 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] ""
04 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
05 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] ""
06 Content d1 l4 code=- table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] "After code"
07 Content d2 l0 code=- table=- quote=Quote sel=1 coll=0 conn=[] img=[] spans=[] "> Quote text"
08 Content d3 l0 code=- table=- quote=Attribution sel=1 coll=0 conn=[] img=[] spans=[] "-- Author"
09 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
10 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
11 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
12 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
13 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
14 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
15 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
16 Content d1 l2 code=- table=Body quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
17 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
18 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
19 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
20 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
21 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
22 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
23 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
24 HeadingSeparator d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "============================================"
25 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
26 HeadingSeparator d1 l1 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "-------"
27 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
28 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
"#,
    );
}

#[test]
fn stream_rows_table_row_selection() {
    assert_snapshot(
        &stream_snapshot(Scenario::TableRowSelection),
        r#"cursor=Some((16, 0))
00 DateHeader "── 2025-12-21 ──"
01 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..8] "Root Ref"
02 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Code"
03 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
04 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
05 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
06 Content d1 l4 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "After code"
07 Content d2 l0 code=- table=- quote=Quote sel=0 coll=0 conn=[] img=[] spans=[] "> Quote text"
08 Content d3 l0 code=- table=- quote=Attribution sel=0 coll=0 conn=[] img=[] spans=[] "-- Author"
09 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
10 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
11 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
12 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
13 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
14 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
15 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
16 Content d1 l2 code=- table=Body quote=None sel=1 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
17 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
18 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
19 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
20 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
21 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
22 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
23 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
24 HeadingSeparator d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "============================================"
25 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
26 HeadingSeparator d1 l1 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "-------"
27 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
28 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
"#,
    );
}

#[test]
fn stream_rows_edit_nested() {
    assert_snapshot(
        &stream_snapshot(Scenario::EditNested),
        r#"cursor=Some((8, 0))
00 DateHeader "── 2025-12-21 ──"
01 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..8] "Root Ref"
02 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[C0] img=[] spans=[] "Code"
03 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] ""
04 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
05 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] ""
06 Content d1 l4 code=- table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] "After code"
07 Content d2 l0 code=- table=- quote=Quote sel=0 coll=0 conn=[C2] img=[] spans=[] "> Quote text"
08 Content d3 l0 code=- table=- quote=None sel=0 coll=0 conn=[C4] img=[] spans=[] "-- Author"
09 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
10 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
11 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
12 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
13 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
14 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
15 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
16 Content d1 l2 code=- table=Body quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
17 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
18 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
19 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
20 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
21 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
22 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
23 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
24 HeadingSeparator d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "============================================"
25 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
26 HeadingSeparator d1 l1 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "-------"
27 Spacing d0 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
28 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
"#,
    );
}
