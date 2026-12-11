//! Backlinks path characterisation snapshots (`render_single_block`).

use super::{Scenario, assert_snapshot, backlinks_snapshot};

#[test]
fn backlinks_rows_select_subtree() {
    assert_snapshot(
        &backlinks_snapshot(Scenario::SelectSubtree),
        r#"cursor=Some((6, 0))
00 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Host content"
01 BacklinksSpacing
02 BacklinksHeader section=true "Backlinks"
03 BacklinksSpacing
04 BacklinksHeader section=false "Source"
05 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..9] "Root Host"
06 Content d1 l0 code=- table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] "Code"
07 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] ""
08 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
09 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] ""
10 Content d1 l4 code=- table=- quote=None sel=1 coll=0 conn=[] img=[] spans=[] "After code"
11 Content d2 l0 code=- table=- quote=Quote sel=1 coll=0 conn=[] img=[] spans=[] "> Quote text"
12 Content d3 l0 code=- table=- quote=Attribution sel=1 coll=0 conn=[] img=[] spans=[] "-- Author"
13 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
14 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
15 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
16 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
17 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
18 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
19 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
20 Content d1 l2 code=- table=Body quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
21 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
22 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
23 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
24 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
25 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
26 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
27 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
28 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
29 BacklinksSpacing
"#,
    );
}

#[test]
fn backlinks_rows_table_row_selection() {
    assert_snapshot(
        &backlinks_snapshot(Scenario::TableRowSelection),
        r#"cursor=Some((20, 0))
00 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Host content"
01 BacklinksSpacing
02 BacklinksHeader section=true "Backlinks"
03 BacklinksSpacing
04 BacklinksHeader section=false "Source"
05 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..9] "Root Host"
06 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Code"
07 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
08 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
09 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
10 Content d1 l4 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "After code"
11 Content d2 l0 code=- table=- quote=Quote sel=0 coll=0 conn=[] img=[] spans=[] "> Quote text"
12 Content d3 l0 code=- table=- quote=Attribution sel=0 coll=0 conn=[] img=[] spans=[] "-- Author"
13 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
14 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
15 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
16 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
17 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
18 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
19 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
20 Content d1 l2 code=- table=Body quote=None sel=1 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
21 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
22 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
23 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
24 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
25 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
26 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
27 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
28 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
29 BacklinksSpacing
"#,
    );
}

#[test]
fn backlinks_rows_edit_nested() {
    assert_snapshot(
        &backlinks_snapshot(Scenario::EditNested),
        r#"cursor=Some((12, 0))
00 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Host content"
01 BacklinksSpacing
02 BacklinksHeader section=true "Backlinks"
03 BacklinksSpacing
04 BacklinksHeader section=false "Source"
05 Content d0 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[5..9] "Root Host"
06 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[C0] img=[] spans=[] "Code"
07 Content d1 l- code=Header/rust/-/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] ""
08 Content d1 l2 code=Content/rust/1/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[0..3,3..6,6..7,7..8,8..9,9..10] "let x = 1;"
09 Content d1 l- code=Footer/rust/-/1 table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] ""
10 Content d1 l4 code=- table=- quote=None sel=0 coll=0 conn=[V2] img=[] spans=[] "After code"
11 Content d2 l0 code=- table=- quote=Quote sel=0 coll=0 conn=[C2] img=[] spans=[] "> Quote text"
12 Content d3 l0 code=- table=- quote=None sel=0 coll=0 conn=[C4] img=[] spans=[] "-- Author"
13 Content d1 l- code=Header/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
14 Content d1 l1 code=Content/sh/1/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..2] "ls"
15 Content d1 l- code=Footer/sh/-/1 table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
16 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] ""
17 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╭───────────╮"
18 Content d1 l0 code=- table=Header quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ A   │ B   │"
19 Content d1 l1 code=- table=Delimiter quote=None sel=0 coll=0 conn=[] img=[] spans=[] "├─────┼─────┤"
20 Content d1 l2 code=- table=Body quote=None sel=0 coll=0 conn=[] img=[] spans=[] "│ 1   │ 2   │"
21 Content d1 l- code=- table=Border quote=None sel=0 coll=0 conn=[] img=[] spans=[] "╰───────────╯"
22 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Image Alt"
23 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#0/4] spans=[] <40 spaces>
24 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#1/4] spans=[] <40 spaces>
25 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#2/4] spans=[] <40 spaces>
26 ImagePlaceholder d1 l- code=- table=- quote=None sel=0 coll=0 conn=[] img=[0..40:assets/logo.png#3/4] spans=[] <40 spaces>
27 Content d1 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[0..7] "Heading"
28 Content d2 l0 code=- table=- quote=None sel=0 coll=0 conn=[] img=[] spans=[] "Under heading"
29 BacklinksSpacing
"#,
    );
}
