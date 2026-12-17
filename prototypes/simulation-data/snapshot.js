function snapshot() {
  return `
    <h2>Simulation data</h2>
    <div class="snapshot-grid">
      ${metric('car', 'Vehicles on map', reading('vehicles'))}
      ${metric('clock', 'Simulation time', reading('clock'), '<small>Monday</small>')}
      ${metric('demand', 'Traffic demand', reading('demand'), `<small>${reading('relative')}</small>`)}
      ${metric('next', reading('nextHeading'), reading('forecast'), `<small>${reading('countdown')}</small>`)}
    </div>
    <p class="explanation">${demandExplanation}</p>
    ${technicalDetails()}
  `;
}
