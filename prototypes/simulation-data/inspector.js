function inspector() {
  return `
    <h2>Simulation data</h2>
    <div class="inspector-readings">
      ${metric('clock', 'Simulation time', `Monday ${reading('clock')}`)}
      ${metric('car', 'Vehicles on map', reading('vehicles'))}
      ${metric('demand', 'Traffic demand', `${reading('demand')} <small>· ${reading('relative')}</small>`)}
      ${metric('next', reading('nextHeading'), reading('forecast'), `<small>${reading('countdown')}</small>`)}
    </div>
    <p class="explanation">${demandExplanation}</p>
    ${technicalDetails()}
  `;
}
