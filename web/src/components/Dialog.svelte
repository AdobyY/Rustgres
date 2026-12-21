<script lang="ts">
  import type { Question } from "../lib/app.svelte";

  let { question }: { question: Question } = $props();
  let dialog: HTMLDialogElement;

  $effect(() => dialog.showModal());
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="question-title"
  aria-describedby="question-text"
  oncancel={(event) => {
    event.preventDefault();
    question.answer(false);
  }}
>
  <h2 id="question-title">{question.title}</h2>
  <p id="question-text">{question.text}</p>
  <div>
    <!-- The safe answer comes first, so it has the focus. -->
    <button onclick={() => question.answer(false)}>Cancel</button>
    <button class="danger" onclick={() => question.answer(true)}>{question.confirm}</button>
  </div>
</dialog>

<style>
  dialog { max-width: 440px; padding: 20px; border: 1px solid var(--border); border-radius: 6px; background: var(--surface); color: var(--text); }
  dialog::backdrop { background: rgb(0 0 0 / 0.5); }
  p { margin: 8px 0 20px; }
  div { display: flex; justify-content: flex-end; gap: 8px; }
</style>
