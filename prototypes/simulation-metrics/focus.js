function focusChart() {
  return monitor('Choose a card to enlarge its chart', 'focus-view', `
    ${focusCards()}
    <div class="focus-plots">${focusPlots(state.metric)}</div>`);
}

function focusCards() {
  return `<div class="value-strip" role="group" aria-label="Choose a chart to enlarge">
    ${metrics.map((_, index) => metricCard(index)).join('')}
  </div>`;
}

function focusPlots(focused) {
  const others = metrics.map((_, index) => index).filter(index => index !== focused);
  return `${monitorChart(focused, 'enlarged')}
    <div class="chart-grid">${others.map(index => monitorChart(index, 'small-plot')).join('')}</div>`;
}
