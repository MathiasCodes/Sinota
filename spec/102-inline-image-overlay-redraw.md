# Inline Image Overlay Redraw

## Depends on
  - 40-rendering-pipeline.md (render order, redraw strategy, performance budget)
  - 66-page-link-autocomplete.md (inline popup behavior)
  - 101-tag-autocomplete.md (inline popup behavior)

---

## 1. Goals & Non-Goals

### Goals
- Ensure popup and overlay movement does not leave stale pixels or glyphs over inline images
- Preserve the existing typing feel by keeping the workaround off the hot path unless inline images and overlays are both present
- Keep detection bounded to cheap rectangle checks over already-available render commands
- Support both autocomplete popups and other runtime overlays that can visually cover inline images
- Avoid full-screen flashing or terminal-wide clear operations when overlays interact with inline images

### Non-Goals
- General full-screen redraw after every keystroke
- Accessibility-hostile terminal flashing as part of normal popup interaction
- Recomputing inline-image layout solely for overlap detection
- New image backends or protocol-specific rendering features
- Solving terminals that fundamentally cannot redraw protocol images correctly without a clear

---

## 2. Problem Model

- Inline images are rendered through terminal image protocols after the main viewport buffer is drawn.
- Popup and dialog overlays are drawn later in the same render cycle and may partially cover those image regions.
- When such an overlay moves, resizes, or closes, the previously covered image region MUST be visually correct on the next frame.
- Because terminal image protocols may not reliably repaint previously overdrawn cells through ordinary buffer diffs alone, Sinota needs a targeted overlap mitigation for this case.

---

## 3. Overlay Types In Scope

The redraw guard applies only to overlays rendered inside the terminal frame that can cover viewport content, including:
- page-link autocomplete popup
- tag autocomplete popup
- centered runtime overlays such as quick open, command list, workspace switcher, rename-page dialog, and delete-page dialog

Status-bar text and ordinary viewport content are out of scope.

---

## 4. Behavioral Requirements

### 4.1 When Overlay/Image Mitigation Is Evaluated

The mitigation MUST only be evaluated when all of the following are true:
- inline-image rendering backend is active
- the current frame has at least one visible inline-image render command
- the current frame has at least one in-scope popup/overlay rectangle

If any of these conditions is false, no special overlay/image redraw handling is performed.

### 4.2 When Inline Images Must Be Temporarily Suppressed

Sinota MUST temporarily suppress protocol-image drawing for the current frame when:
- an in-scope popup/overlay rectangle in the current frame intersects a visible inline-image render rectangle

This includes:
- popup opens over an image
- popup moves from one position to another across an image
- overlay size changes while covering an image

Suppression means:
- the underlying viewport buffer remains rendered normally
- the intersecting protocol-image command is skipped for that frame
- non-intersecting inline-image commands still render normally

When the overlay no longer intersects that image region on a later frame, the image MUST render normally again without requiring a terminal-wide clear.

### 4.3 When Suppression Is Not Required

No special suppression is required when:
- no visible inline-image rectangle intersects any current in-scope overlay rectangle
- overlay state changes but no inline images are visible
- inline images are visible but no in-scope popup/overlay is present in the current frame

---

## 5. Performance Guardrails

### 5.1 Hot-Path Constraint

Ordinary typing without visible inline images and without active popup/overlay UI MUST NOT pay meaningful extra cost for this feature.

### 5.2 Allowed Data Sources

Overlap detection MUST reuse data already available in the render cycle:
- current inline-image render commands (`x`, `y`, `width`, `height`)
- current overlay rectangle(s)

The mitigation MUST NOT trigger additional document scans, wrapping passes, or inline-image layout rebuilds just to detect overlap.

### 5.3 Detection Strategy

Overlap detection MUST be implemented as rectangle intersection tests only.

Expected flow:
1. Fast-exit if inline-image backend is inactive.
2. Fast-exit if there are no current inline-image render commands.
3. Fast-exit if there is no relevant current overlay rectangle.
4. Only then test visible image rectangles for intersection against the current overlay rectangle set.

### 5.4 Complexity Budget

Per-frame overlap detection should be proportional only to the number of visible inline-image rectangles and relevant overlay rectangles in the current frame.

No unbounded scan over the full document or full visual row history is allowed for this feature.

---

## 6. State Tracking

- Sinota MAY keep minimal current-frame overlay geometry in local render-cycle state if that simplifies command filtering.
- The mitigation MUST NOT duplicate image data or visual row buffers.
- No previous-frame overlay state is required for the suppression-based approach.

---

## 7. Render-Order Expectations

- Viewport content is rendered first.
- Inline images are rendered on top of the viewport content.
- Popups and overlays are rendered after inline images.
- If the mitigation determines that an overlay would cover a protocol-image region, Sinota MUST omit that protocol-image draw command for the current frame instead of clearing the terminal.
- The visible result under the overlay may therefore fall back to the ordinary viewport buffer content for the obscured region during overlap.

---

## 8. Acceptance Tests

### A1 — No Images, No Costly Path
Given: No active inline-image backend or no visible inline images
When: User types and opens/closes popups
Then: No overlay/image mitigation is evaluated beyond the documented fast exits

### A2 — Popup Over Image Closes Cleanly
Given: An autocomplete popup overlaps a visible inline image
When: The popup closes
Then: The previously covered image region is fully restored on the next frame

### A3 — Popup Moves Across Image
Given: An autocomplete popup overlaps a visible inline image
When: Query changes move or resize the popup
Then: Both the old and new overlapped regions redraw correctly without stale popup artifacts

### A4 — No Intersection, No Full Redraw
Given: Visible inline images and an open popup
When: The popup does not intersect any visible image rectangle
Then: No image-suppression path is triggered solely because the popup changed

### A4b — Only Intersecting Images Are Suppressed
Given: Multiple visible inline images and an open popup
When: The popup intersects only one visible image rectangle
Then: Only the intersecting image command is skipped for that frame
And: non-intersecting visible image commands still render normally

### A5 — Dialog Overlay Over Image
Given: A centered runtime overlay covers part of a visible inline image
When: The overlay closes
Then: The image region beneath it is restored on the next frame

---

## End of Spec
