function pairCharts() {
  const others = metrics.map((_, index) => index).filter(index => index !== state.metric && index !== state.reference);
  return monitor('Choose a card, then add a comparison', 'pair-view', `
    ${focusCards()}
    <label class="comparison-picker"><span>Compare with</span>
      <select class="button small" data-reference>
        ${metrics.map((metric, index) => index !== state.metric
          ? `<option value="${index}" ${index === state.reference ? 'selected' : ''}>${metric.name}</option>` : '').join('')}
      </select></label>
    <div class="focus-plots comparison-plots">${monitorChart(state.metric, 'enlarged')}
      ${monitorChart(state.reference, 'enlarged')}</div>
    <div class="chart-grid mini-grid">${others.map(index => monitorChart(index, 'small-plot')).join('')}</div>`);
}
