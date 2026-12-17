function peekChart() {
  return monitor('Hover to preview · Select to pin', 'peek-view', `
    ${focusCards()}
    <div class="focus-plots" data-peek-plots>${focusPlots(state.metric)}</div>`);
}

function previewChart(index) {
  const plots = stage.querySelector('[data-peek-plots]');
  if (!plots || index === Number(plots.querySelector('.enlarged').dataset.chart)) return;
  stage.querySelectorAll('[data-action="metric"]').forEach(card => {
    card.toggleAttribute('data-preview', Number(card.dataset.value) === index && index !== state.metric);
  });
  plots.innerHTML = focusPlots(index);
  state.hover = null;
  refreshLive();
}

document.addEventListener('pointerover', event => {
  const card = event.target.closest('.peek-view [data-action="metric"]');
  if (event.pointerType === 'mouse' && card) previewChart(Number(card.dataset.value));
});

document.addEventListener('pointerout', event => {
  const cards = event.target.closest('.peek-view .value-strip');
  if (event.pointerType === 'mouse' && cards && !cards.contains(event.relatedTarget)) previewChart(state.metric);
});

document.addEventListener('focusin', event => {
  if (event.target.matches('.peek-view [data-action="metric"]:focus-visible')) previewChart(Number(event.target.dataset.value));
});

document.addEventListener('focusout', event => {
  const cards = event.target.closest('.peek-view .value-strip');
  if (cards && !cards.contains(event.relatedTarget)) previewChart(state.metric);
});
