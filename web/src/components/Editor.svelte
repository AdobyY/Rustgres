<script lang="ts" module>
  import type { EditorState } from "@codemirror/state";
  import type { Tab } from "../lib/tabs.svelte";

  /** Each tab keeps its cursor and undo history, also while no editor is shown. */
  const states = new WeakMap<Tab, EditorState>();
</script>

<script lang="ts">
  import { EditorView } from "@codemirror/view";
  import { onMount } from "svelte";
  import { report } from "../lib/app.svelte";
  import { catalog } from "../lib/catalog.svelte";
  import { editorState, language, setError, sqlWith } from "../lib/editor";
  import { run, runAll, useEditor } from "../lib/run";

  let { tab }: { tab: Tab } = $props();

  let host: HTMLDivElement;
  let view = $state.raw<EditorView>();
  let shown: { tab: Tab; replaced: number } | undefined;

  onMount(() => {
    view = new EditorView({ parent: host });
    useEditor(view);
    return () => {
      useEditor(undefined);
      if (view && shown) states.set(shown.tab, view.state);
      view?.destroy();
    };
  });

  $effect(() => {
    if (!view) return;
    const current = tab;
    const { replaced } = current;
    if (shown?.tab === current && shown.replaced === replaced) return;
    if (shown) states.set(shown.tab, view.state);
    const fresh = () =>
      editorState(current.sql, {
        run: () => run(current),
        runAll: () => runAll(current),
        cancel: () => {
          if (current.running) report(current.cancel());
          return current.running;
        },
        changed: (text) => current.edit(text),
      });
    const saved = states.get(current);
    view.setState(saved && saved.doc.toString() === current.sql ? saved : fresh());
    shown = { tab: current, replaced };
    view.focus();
  });

  /** Completion follows the schema. */
  const sqlLanguage = $derived(sqlWith(catalog.namespace, (text) => catalog.columnsIn(text)));
  $effect(() => {
    void tab.id;
    void tab.replaced;
    view?.dispatch({ effects: language.reconfigure(sqlLanguage) });
  });

  $effect(() => catalog.completeFor(tab.sql));

  $effect(() => {
    view?.dispatch({ effects: setError.of(tab.errorAt) });
  });
</script>

<div class="editor" bind:this={host}></div>

<style>
  .editor { height: 100%; min-height: 0; overflow: hidden; }
</style>
