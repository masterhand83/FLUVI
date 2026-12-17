function inPlaceChart() {
  return monitor('Enlarge a chart without moving its row', 'in-place-view', `
    ${focusCards()}
    <div class="focus-plots">${metrics.map((_, index) =>
      monitorChart(index, index === state.metric ? 'enlarged' : 'small-plot')).join('')}</div>`);
}
