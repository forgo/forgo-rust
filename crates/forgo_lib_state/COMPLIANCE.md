# Compliance

The step semantics follow UML statecharts (OMG UML 2.5.1, §14.2.3):
events go to the innermost state first, then its ancestors. A transition
exits the states from the current one up to the innermost state that
strictly contains both its source and its target, innermost first. Then
comes the transition's own effect, then the entries down to the target,
outermost first, then its initial children. A transition to the state
itself, or to an ancestor, is external: the state is left and entered
again. Internal transitions (`stay`, `update`) leave and enter nothing.

| Check | Result |
|---|---|
| A hand-checked chart (two trees, three levels): moves within a parent, from deep inside one tree to another, handled by an ancestor, to itself, into a parent with initial children, stays, and unhandled events | exact effect sequences |
| Random statecharts against a reference written from the rules with explicit ancestor lists | 3,000 charts of up to 12 states (random parents, initial children and transitions), 30 steps each: the same outcome, state and effects every step |
| `start` | enters from the top, then initial children |
| Exploration | states and edges in breadth-first order; dead ends, unhandled events and unreachable states; the state limit; Mermaid and DOT output exactly, with quotes escaped |
| `table!` | every kind of row (go and stay, with and without effects and guards), rows in order, bindings, or-patterns, the recorded rows |
| Testing kit | replay finds the first step that changed; a walk stops at the step that breaks the invariant, and its trace replays; coverage counts distinct transitions |
| The same machines in other libraries ([bench](../forgo_lib_state_bench)) | by hand, statig and rust-fsm end in the same state with the same effects on 100,000 random events |
