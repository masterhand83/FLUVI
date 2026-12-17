function schedule() {
  return `
    <h2>Traffic demand schedule</h2>
    <div class="schedule-stops">
      <div class="schedule-stop">
        <span class="metric-label">Now · Monday ${reading('clock')}</span>
        <strong>${reading('demand')}</strong> <span>${reading('relative')}</span>
      </div>
      <div class="schedule-stop">
        <span class="metric-label">${reading('scheduleHeading')}</span>
        <strong>0.40×</strong> <span>60% below baseline</span>
        <small>${reading('countdown')}</small>
      </div>
    </div>
    <div class="schedule-count">${icon('car')} <strong>${reading('vehicles')}</strong> vehicles on map</div>
    <p class="explanation">${demandExplanation}</p>
    ${technicalDetails()}
  `;
}
