/* All three scopes edit the same per-street value; there is no master switch. */
(() => {
    const controls = [];
    function refresh() {
        for (const { input, streets } of controls) {
            const eligible = streets().filter(window.isUTurnEligible);
            const enabled = eligible.filter(street => street.uTurnEnabled === true).length;
            input.disabled = eligible.length === 0;
            input.checked = eligible.length > 0 && enabled === eligible.length;
            input.indeterminate = enabled > 0 && enabled < eligible.length;
        }
    }
    function attach(host, id, text, streets) {
        host.classList.add('u-turn-controls');
        const label = document.createElement('label');
        label.className = 'd-flex align-items-center gap-2 mb-2';
        const input = document.createElement('input');
        input.type = 'checkbox';
        input.id = id;
        input.className = 'form-check-input';
        const help = document.createElement('small');
        help.id = `${id}Help`;
        help.className = 'form-text text-muted';
        help.textContent = tr('uTurns.help');
        input.setAttribute('aria-describedby', help.id);
        label.append(input, text);
        host.append(label, help);
        controls.push({ input, streets });
        input.addEventListener('change', () => {
            const enabled = input.checked;
            window.streetEditPause?.();
            for (const street of streets().filter(window.isUTurnEligible)) {
                street.uTurnEnabled = enabled;
            }
            refresh();
        });
        refresh();
    }
    window.uTurnControls = { attach, refresh };
    attach(document.getElementById('mapUTurnControls'), 'toggleUTurnMap',
        tr('uTurns.map'), () => window.calles || []);
    document.addEventListener('street-lane-directions-changed', refresh);
    document.addEventListener('street-drawn', refresh);
    document.addEventListener('DOMContentLoaded', refresh);
})();
