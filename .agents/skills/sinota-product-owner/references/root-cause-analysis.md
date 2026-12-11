# Root-Cause Analysis

## Evidence Order

1. Read the relevant spec and state the expected behaviour.
2. Record the observed behaviour and a minimal reproduction through the real
   entry point.
3. Trace the entry point through the affected code and tests.
4. Decide whether the mismatch lies in the implementation, the spec, the test
   expectations, or the report itself.
5. Identify the narrowest correction and the regression test that would have
   caught it.

After an ineffective fix, revisit the hypothesis and evidence instead of
stacking further changes.

## Result

- observed and expected behaviour;
- affected files and symbols;
- root cause, or the clearly bounded remaining uncertainty;
- proposed correction and regression test;
- whether a user decision or spec change is needed;
- simple bugfix or initiative.
