function guide() {
  return `
    <h2>What is happening?</h2>
    <p class="guide-status">${icon('clock')} Monday ${reading('clock')} <span>${icon('car')} ${reading('vehicles')} vehicles on map</span></p>
    <div class="guide-answer">
      <h3>How much traffic is trying to enter?</h3>
      <p>Demand is <strong>${reading('relative')}</strong> (${reading('demand')}). The baseline is the run’s reference level.</p>
    </div>
    <div class="guide-answer">
      <h3>When does demand change?</h3>
      <p>${reading('forecastSentence')} <small>${reading('countdown')}</small></p>
    </div>
    ${technicalDetails()}
  `;
}
