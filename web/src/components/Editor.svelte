<script lang="ts">
  import type { EditorState } from "@codemirror/state";
  import { EditorView } from "@codemirror/view";
  import { onMount } from "svelte";
  import { report } from "../lib/app.svelte";
  import { editorState, setError } from "../lib/editor";
  import { run, runAll, useEditor } from "../lib/run";
  import type { Tab } from "../lib/tabs.svelte";

  let { tab }: { tab: Tab } = $props();

  let host: HTMLDivElement;
  let view = $state.raw<EditorView>();
  /** Each tab keeps its cursor and undo history. */
  const states = new Map<string, EditorState>();
  let shown: { id: string; replaced: number } | undefined;

  onMount(() => {
    view = new EditorView({ parent: host });
    useEditor(view);
    return () => {
      useEditor(undefined);
      view?.destroy();
    };
  });

  $effect(() => {
    if (!view) return;
    const { id, replaced } = tab;
    if (shown?.id === id && shown.replaced === replaced) return;
    if (shown) states.set(shown.id, view.state);
    if (shown?.id === id) states.delete(id);
    const current = tab;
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
    const saved = states.get(id);
    view.setState(saved && saved.doc.toString() === current.sql ? saved : fresh());
    shown = { id, replaced };
    view.focus();
  });

  $effect(() => {
    view?.dispatch({ effects: setError.of(tab.errorAt) });
  });
</script>

<div class="editor" bind:this={host}></div>

<style>
  .editor { height: 100%; min-height: 0; overflow: hidden; }
</style>
