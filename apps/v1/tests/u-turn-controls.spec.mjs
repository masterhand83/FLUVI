import { describe, expect, it } from 'vitest';
import { openSimulator } from './helpers/simulator.mjs';

describe('U-turn controls and map persistence', () => {
    for (const usePixi of [false, true]) {
        it(`edits all, selected and individual streets (${usePixi ? 'Pixi' : 'Canvas'})`, async () => {
            const sim = await openSimulator({ usePixi, languagePreference: usePixi ? 'en' : 'es' });
            const { page } = sim;
            try {
                if (usePixi) await page.waitForFunction(() => window.pixiApp?.cameraController, { polling: 100 });
                await page.evaluate(() => window.hideLoadingScreen?.());
                await page.waitForFunction(() => getComputedStyle(document.getElementById('loadingScreen')).display === 'none', { polling: 100 });
                const points = await page.evaluate(() => {
                    limpiarSimulacionActual();
                    for (const [name, y, type] of [['A', 100, 'conexion'], ['B', 140, 'generador'], ['C', 240, 'conexion'], ['Sink', 280, 'devorador']]) {
                        const street = window.crearCalle(name, 10, type, 100, y, 0, 0, 2, 0);
                        street.laneDirections = [1, -1];
                    }
                    actualizarSelectorCalles();
                    const camera = window.USE_PIXI && window.pixiApp?.cameraController;
                    if (camera) {
                        camera.scale = 2;
                        camera.offsetX = camera.offsetY = 20;
                        camera.applyTransform();
                        camera.updateGlobals();
                        window.pixiApp.sceneManager.renderAll();
                    } else {
                        escala = 2; offsetX = offsetY = 20;
                        window.escala = escala; window.offsetX = offsetX; window.offsetY = offsetY;
                    }
                    window.renderizarCanvas();
                    const c = document.getElementById('simuladorCanvas'), r = c.getBoundingClientRect();
                    const screen = camera ? window.pixiApp.app.screen : c;
                    return [[90, 90], [160, 160]].map(([x, y]) => {
                        const p = camera ? camera.worldToScreen(x, y) : { x: x * window.escala + window.offsetX, y: y * window.escala + window.offsetY };
                        return { x: r.left + p.x * r.width / screen.width, y: r.top + p.y * r.height / screen.height };
                    });
                });
                const values = () => page.evaluate(() => window.calles.map(street => street.uTurnEnabled));
                expect(await values()).toEqual([false, false, false, false]);
                await page.$eval('#toggleUTurnMap', input => input.click());
                expect(await values()).toEqual([true, true, true, false]);
                // Pausing can finish an edit and refresh controls. Preserve the requested value.
                await page.evaluate(() => {
                    const pause = window.streetEditPause;
                    window.streetEditPause = () => { pause(); window.uTurnControls.refresh(); };
                    try { document.getElementById('toggleUTurnMap').click(); }
                    finally { window.streetEditPause = pause; }
                });
                expect(await values()).toEqual([false, false, false, false]);
                await page.$eval('#toggleUTurnMap', input => input.click());
                await page.select('#selectCalle', '2');
                await page.$eval('#toggleUTurnStreet', input => input.click());
                expect(await values()).toEqual([true, true, false, false]);
                expect(await page.$eval('#toggleUTurnMap', input => input.indeterminate)).toBe(true);
                await page.select('#selectCalle', '0');
                await page.$eval('#toggleUTurnStreet', input => input.click());
                await page.$eval('#streetInspectorClose', button => button.click());
                await page.keyboard.down('Shift');
                await page.mouse.move(points[0].x, points[0].y);
                await page.mouse.down();
                await page.mouse.move(points[1].x, points[1].y, { steps: 5 });
                await page.mouse.up();
                await page.keyboard.up('Shift');
                expect(await page.evaluate(() => window.bulkStreetEditor.getSelected().map(s => s.nombre))).toEqual(['A', 'B']);
                expect(await page.$eval('#toggleUTurnSelected', input => input.indeterminate)).toBe(true);
                await page.$eval('#toggleUTurnSelected', input => input.click());
                expect(await values()).toEqual([true, true, false, false]);
                await page.$eval('#toggleUTurnSelected', input => input.click());
                expect(await values()).toEqual([false, false, false, false]);
                await page.$eval('#toggleUTurnSelected', input => input.click());
                expect(await values()).toEqual([true, true, false, false]);

                // Bulk controls are edits, not defaults for streets added later.
                expect(await page.evaluate(() => window.crearCalle('New', 10, 'conexion', 100, 320, 0, 0, 2, 0).uTurnEnabled)).toBe(false);
                await page.keyboard.press('Escape');
                await page.select('#selectCalle', '0');
                await page.evaluate(() => {
                    const street = window.calles[0];
                    street.arreglo[0][9] = 6;
                    document.getElementById('btnPaso').click();
                    // The harness freezes animation frames; drive one Pixi frame explicitly.
                    if (window.USE_PIXI) window.pixiApp.sceneManager.update(1);
                });
                expect(await page.evaluate(() => window.calles[0].arreglo.map(lane => [...lane]))).toEqual([
                    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                    [0, 0, 0, 0, 0, 0, 0, 0, 0, 6],
                ]);
                if (usePixi) {
                    expect(await page.evaluate(() => {
                        const scene = window.pixiApp.sceneManager;
                        const road = window.calles[0], renderer = scene.carroRenderer;
                        return {
                            oldExists: scene.carroSprites.has(renderer.getCarroId(road, 0, 9)),
                            rotation: Math.abs(scene.carroSprites.get(renderer.getCarroId(road, 1, 9))?.rotation),
                        };
                    })).toEqual({ oldExists: false, rotation: Math.PI });
                }
                // Direction and lane edits must disable the control without erasing the preference.
                await page.$eval('#streetInspectorLaneDirections button', button => button.click());
                expect(await page.$eval('#toggleUTurnStreet', input => input.disabled)).toBe(true);
                await page.$eval('#streetInspectorLaneDirections button', button => button.click());
                expect(await page.$eval('#toggleUTurnStreet', input => input.checked && !input.disabled)).toBe(true);
                await page.evaluate(() => window.editorCalles.aplicarNuevasDimensiones(window.calles[0], 12, 3));
                await page.select('#selectCalle', '0');
                expect(await page.$eval('#toggleUTurnStreet', input => input.disabled)).toBe(true);
                await page.evaluate(() => window.editorCalles.aplicarNuevasDimensiones(window.calles[0], 10, 2));
                await page.select('#selectCalle', '0');
                expect(await page.$eval('#toggleUTurnStreet', input => input.checked && !input.disabled)).toBe(true);

                const saved = await page.evaluate(async () => {
                    const oldPrompt = window.prompt, oldCreate = URL.createObjectURL;
                    let blob;
                    window.prompt = () => 'U-turn test';
                    URL.createObjectURL = value => { blob = value; return 'blob:test'; };
                    try { window.guardarSimulacion(); return JSON.parse(await blob.text()); }
                    finally { window.prompt = oldPrompt; URL.createObjectURL = oldCreate; }
                });
                expect(saved.calles.map(street => street.uTurnEnabled)).toEqual([true, true, false, false, false]);
                const load = async data => {
                    await page.evaluate(payload => {
                        window.__previousUTurnRoad = window.calles[0];
                        window.confirm = () => true;
                        window.cargarSimulacion({ target: { files: [new File([JSON.stringify(payload)], 'turns.json')], value: '' } });
                    }, data);
                    await page.waitForFunction(() => window.calles.length === 5 && window.calles[0] !== window.__previousUTurnRoad, { polling: 100 });
                };
                await load(saved);
                expect(await values()).toEqual([true, true, false, false, false]);
                expect(await page.$eval('#toggleUTurnMap', input => input.indeterminate)).toBe(true);
                for (const street of saved.calles) delete street.uTurnEnabled;
                await load(saved);
                expect(await values()).toEqual([false, false, false, false, false]);
                await page.evaluate(() => { window.confirm = () => true; window.nuevaSimulacion(); });
                expect(await page.$eval('#toggleUTurnMap', input => input.disabled && !input.checked && !input.indeterminate)).toBe(true);
                expect(sim.pageErrors).toEqual([]);
            } finally { await sim.close(); }
        }, 60000);
    }
});
