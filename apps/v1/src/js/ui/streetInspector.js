(() => {
	const button = document.getElementById("drawStreetButton");
	const inspector = document.getElementById("streetInspector");
	const closeButton = document.getElementById("streetInspectorClose");
	const fields = {
		name: document.getElementById("streetInspectorName"),
		x: document.getElementById("streetInspectorX"),
		y: document.getElementById("streetInspectorY"),
		endX: document.getElementById("streetInspectorEndX"),
		endY: document.getElementById("streetInspectorEndY"),
		angle: document.getElementById("streetInspectorAngle"),
		cells: document.getElementById("streetInspectorCells"),
		lanes: document.getElementById("streetInspectorLanes"),
		type: document.getElementById("streetInspectorType"),
		generation: document.getElementById("streetInspectorGeneration"),
		laneChange: document.getElementById("streetInspectorLaneChange"),
		radius: document.getElementById("streetInspectorRadius"),
	};
	const radiusRow = document.getElementById("streetInspectorRadiusRow");
	const isRoundabout = (street) => window.roundaboutStreet?.isRoundabout?.(street) ?? street?.geometryType === "roundabout";
	const GEOMETRY_ERROR_KEYS = {
		"too-long": "streetInspector.errors.geometryTooLong",
		"too-short": "streetInspector.errors.geometryTooShort",
		"invalid-controls": "streetInspector.errors.geometryInvalidControls",
		"invalid-size": "streetInspector.errors.geometryInvalidSize",
		"folded-lane-overlap": "streetInspector.errors.geometryFoldedLaneOverlap",
	};
	const geometryErrorMessage = (reason, fallbackKey) =>
		tr(GEOMETRY_ERROR_KEYS[reason] || fallbackKey);
	const generationRow = document.getElementById("streetInspectorGenerationRow");
	const directionsHost = document.getElementById("streetInspectorLaneDirections");
	const endXRow = document.getElementById("streetInspectorEndXRow");
	const endYRow = document.getElementById("streetInspectorEndYRow");
	const controlsHost = document.getElementById("streetInspectorBezierControls");
	const addControlButton = document.getElementById("streetInspectorAddControl");
	const addChoice = document.getElementById("streetInspectorAddChoice");
	const pointLabel = document.getElementById("streetInspectorSelectedPointLabel");
	const selectedControlPanel = document.getElementById(
		"streetInspectorSelectedControl",
	);
	const deleteControlButton = document.getElementById(
		"streetInspectorDeleteControl",
	);
	const error = document.getElementById("streetInspectorError");
	const canvas = document.getElementById("simuladorCanvas");
	if (!button || !inspector) return;

	let selected = null;
	const uTurnHost = document.createElement('div');
	inspector.querySelector('.street-inspector-details').after(uTurnHost);
	window.uTurnControls.attach(uTurnHost, 'toggleUTurnStreet', tr('uTurns.street'),
		() => selected ? [selected] : []);
	let focusedField = null;
	let committing = false;
	let committingStrength = false;
	let strengthFocused = false;
	let selectedControlIndex = null;
	let selectedSegmentIndex = null;
	let selectedAnchorIndex = null;
	const MAX_CURVE_STRENGTH = 100;
	const isBezier = (street) =>
		!isRoundabout(street) && (window.streetBezier?.isBezier?.(street) ?? Boolean(
			street &&
				(street.bezierGeometry === true ||
					!(
						street.esCurva &&
						Array.isArray(street.vertices) &&
						street.vertices.length > 0
					)) &&
				Array.isArray(street.bezierControls) &&
				Number.isFinite(street.endX) &&
				Number.isFinite(street.endY),
		));
	const sections = (street) => {
		if (window.streetBezier?.segments) return window.streetBezier.segments(street);
		return Array.isArray(street.bezierSegments)
			? street.bezierSegments.map((s) => ({ controls: s.controls.map((p) => ({ ...p })), end: { ...s.end } }))
			: [{ controls: (street.bezierControls || []).map((p) => ({ ...p })), end: { x: street.endX, y: street.endY } }];
	};
	const sectionIndex = (parts) => selectedAnchorIndex != null
		? selectedAnchorIndex
		: selectedSegmentIndex != null ? selectedSegmentIndex : parts.length - 1;
	const candidateWithSections = (street, parts, forceSegments = false) => {
		const candidate = {
			...street,
			bezierGeometry: true,
			esCurva: true,
			endX: parts.at(-1).end.x,
			endY: parts.at(-1).end.y,
		};
		if (forceSegments || Array.isArray(street.bezierSegments) || parts.length > 1) {
			candidate.bezierSegments = parts;
			// Legacy consumers may still inspect this field; segmented roads use the sections.
			candidate.bezierControls = [];
		} else {
			delete candidate.bezierSegments;
			candidate.bezierControls = parts[0].controls.map((p) => ({ ...p }));
		}
		return candidate;
	};
	const editable = Object.values(fields);
	const curveStrength = (street, parts = sections(street)) => {
		let strength = 0;
		parts.forEach((part, index) => {
			const start = index
				? parts[index - 1].end
				: { x: street.x, y: street.y };
			const dx = part.end.x - start.x;
			const dy = part.end.y - start.y;
			const length = Math.hypot(dx, dy);
			if (length < 1e-9) return;
			const nx = -dy / length;
			const ny = dx / length;
			for (const control of part.controls) {
				const deviation = Math.abs(
					(control.x - start.x) * nx + (control.y - start.y) * ny,
				);
				strength = Math.max(strength, deviation / length);
			}
		});
		return Math.min(MAX_CURVE_STRENGTH / 100, strength);
	};
	const withCurveStrength = (street, target) => {
		const parts = sections(street);
		const current = curveStrength(street, parts);
		const ratio = current > 1e-9 ? target / current : null;
		const scaled = parts.map((part, index) => {
			const start = index
				? parts[index - 1].end
				: { x: street.x, y: street.y };
			const dx = part.end.x - start.x;
			const dy = part.end.y - start.y;
			const length = Math.hypot(dx, dy);
			if (length < 1e-9)
				return {
					controls: part.controls.map((point) => ({ ...point })),
					end: { ...part.end },
				};
			const ux = dx / length;
			const uy = dy / length;
			const nx = -uy;
			const ny = ux;
			return {
				controls: part.controls.map((control) => {
					const vx = control.x - start.x;
					const vy = control.y - start.y;
					const along = vx * ux + vy * uy;
					const perpendicular = vx * nx + vy * ny;
					const next = ratio == null ? target * length : perpendicular * ratio;
					return {
						x: start.x + ux * along + nx * next,
						y: start.y + uy * along + ny * next,
					};
				}),
				end: { ...part.end },
			};
		});
		return candidateWithSections(street, scaled);
	};
	// biome-ignore lint/complexity/noExcessiveCognitiveComplexity: Strength commits share the inspector's atomic curve validation path.
	const commitCurveStrength = (input, street = selected) => {
		strengthFocused = false;
		if (
			!input.isConnected ||
			street !== selected ||
			!isBezier(street) ||
			committing ||
			committingStrength
		)
			return true;
		const value = input.value.trim();
		const numeric = Number(value);
		if (value === "" || !Number.isFinite(numeric)) {
			readModel(street);
			return true;
		}
		const target =
			Math.min(MAX_CURVE_STRENGTH, Math.max(0, numeric)) / 100;
		if (Math.abs(target - curveStrength(street)) < 1e-9) {
			readModel(street);
			return true;
		}
		committingStrength = true;
		try {
			if (!applyCurve(withCurveStrength(street, target))) {
				error.textContent = tr('streetInspector.errors.invalidCurve');
				readModel(street);
				return false;
			}
			return true;
		} finally {
			committingStrength = false;
		}
	};
	// biome-ignore lint/complexity/noExcessiveCognitiveComplexity: Rebuilds inspector rows and values from one selected street snapshot.
	const readModel = (calle) => {
		window.uTurnControls.refresh();
		fields.name.value = calle.nombre || "";
		fields.x.value = calle.x ?? "";
		fields.y.value = calle.y ?? "";
		fields.endX.value = calle.endX ?? "";
		fields.endY.value = calle.endY ?? "";
		const roundabout = isRoundabout(calle);
		document.getElementById('streetInspectorXLabel').textContent = roundabout ? tr('streetInspector.centerX') : tr('streetInspector.x');
		document.getElementById('streetInspectorYLabel').textContent = roundabout ? tr('streetInspector.centerY') : tr('streetInspector.y');
		radiusRow.hidden = !roundabout;
		document.getElementById('streetInspectorAngleRow').hidden = roundabout;
		document.getElementById('streetInspectorTypeRow').hidden = roundabout;
		fields.radius.value = roundabout ? calle.innerRadius : "";
		endXRow.hidden = endYRow.hidden = !isBezier(calle);
		fields.angle.value = calle.angulo ?? "";
		fields.cells.value = calle.tamano ?? calle.arreglo?.[0]?.length ?? "";
		fields.cells.readOnly = roundabout;
		fields.angle.readOnly = roundabout;
		fields.type.disabled = roundabout;
		fields.lanes.value = calle.carriles ?? calle.arreglo?.length ?? "";
		if (directionsHost) {
			directionsHost.replaceChildren();
			directionsHost.setAttribute('aria-label', tr('streetInspector.laneDirectionsCount', { count: calle.carriles }));
			for (let lane = 0; lane < calle.carriles; lane++) {
				const row = document.createElement("div");
				row.className = "d-flex align-items-center gap-2 mb-1";
				const number = document.createElement("span");
				number.textContent = String(lane + 1);
				const button = document.createElement("button");
				button.type = "button";
				button.className = "btn btn-sm btn-outline-secondary";
				const updateButton = () => {
					const reversed = calle.laneDirections?.[lane] === -1;
					button.textContent = roundabout ? (reversed ? "↺" : "↻") : reversed ? "←" : "→";
					button.setAttribute("aria-pressed", String(reversed));
					const direction = roundabout
						? tr(reversed ? 'streetInspector.direction.counterclockwise' : 'streetInspector.direction.clockwise')
						: tr(reversed ? 'streetInspector.direction.reverse' : 'streetInspector.direction.forward');
					button.setAttribute("aria-label", tr('streetInspector.laneDirection', { lane: lane + 1, direction }));
				};
				updateButton();
				button.addEventListener("click", () => {
					if (selected !== calle) return;
					window.streetEditPause?.();
					calle.laneDirections = Array.from({ length: calle.carriles }, (_, i) =>
						i === lane ? (calle.laneDirections?.[i] === -1 ? 1 : -1) : (calle.laneDirections?.[i] === -1 ? -1 : 1));
					updateButton();
					// Cars stay at their physical cells; only subsequent movement changes.
					document.dispatchEvent(new CustomEvent("street-lane-directions-changed", { detail: { calle } }));
					refresh();
				});
				row.append(number, button);
				if (calle.tipo === "generador") {
					const label = document.createElement("label");
					label.className = "d-flex align-items-center gap-1";
					const checkbox = document.createElement("input");
					checkbox.type = "checkbox";
					checkbox.className = "form-check-input";
					checkbox.checked = calle.laneGenerationEnabled?.[lane] !== false;
					checkbox.setAttribute("aria-label", tr('streetInspector.generateVehiclesLane', { lane: lane + 1 }));
					checkbox.addEventListener("change", () => {
						if (selected !== calle) return;
						window.streetEditPause?.();
						calle.laneGenerationEnabled = Array.from({ length: calle.carriles }, (_, i) =>
							i === lane ? checkbox.checked : calle.laneGenerationEnabled?.[i] !== false);
					});
					label.append(checkbox, tr('streetInspector.generateVehicles'));
					row.append(label);
				}
				directionsHost.append(row);
			}
		}
		fields.type.value = calle.tipo || "conexion";
		fields.generation.value = Number(calle.probabilidadGeneracion || 0) * 100;
		fields.laneChange.value =
			Number(calle.probabilidadSaltoDeCarril || 0) * 100;
		generationRow.hidden = calle.tipo !== "generador";
		addControlButton.hidden = roundabout || (calle.esCurva && !isBezier(calle));
		if (controlsHost) {
			controlsHost.replaceChildren();
			controlsHost.hidden = !isBezier(calle);
			const parts = isBezier(calle) ? sections(calle) : [];
			const headingRow = document.createElement("div");
			headingRow.className = "street-inspector-bezier-heading";
			const count = document.createElement("strong");
			count.textContent = tr('streetInspector.sectionsCount', { count: parts.length });
			const strength = document.createElement("input");
			strength.id = "streetInspectorBezierStrength";
			strength.type = "number";
			strength.className = "street-inspector-strength";
			strength.min = "0";
			strength.max = String(MAX_CURVE_STRENGTH);
			strength.step = "1";
			strength.inputMode = "decimal";
			strength.value = String(Math.round(curveStrength(calle, parts) * 100));
			strength.disabled = !parts.some((part) => part.controls.length > 0);
			strength.setAttribute(
				"aria-label",
				tr('streetInspector.strength', { min: 0, max: MAX_CURVE_STRENGTH }),
			);
			strength.addEventListener("focus", () => {
				strengthFocused = true;
			});
			strength.addEventListener("blur", () => {
				strengthFocused = false;
				commitCurveStrength(strength, calle);
			});
			strength.addEventListener("keydown", (event) => {
				if (event.key === "Enter") {
					event.preventDefault();
					commitCurveStrength(strength, calle);
				} else if (event.key === "Escape") {
					event.preventDefault();
					strengthFocused = false;
					readModel(calle);
				}
			});
			headingRow.append(count, strength);
			controlsHost.append(headingRow);
			const addRow = (labelText, kind, segmentIndex, controlIndex) => {
				const row = document.createElement("div");
				row.className = `street-inspector-control ${kind === "anchor" ? "anchor" : ""}`;
				const select = document.createElement("button");
				select.type = "button";
				select.className =
					"btn btn-sm btn-outline-secondary street-inspector-control-label";
				select.textContent = labelText;
				select.setAttribute("aria-pressed", String(kind === "anchor" ? selectedAnchorIndex === segmentIndex : selectedAnchorIndex == null && selectedSegmentIndex === segmentIndex && selectedControlIndex === controlIndex));
				select.addEventListener("click", () => kind === "anchor" ? selectAnchor(segmentIndex) : selectControl(segmentIndex, controlIndex));
				const remove = document.createElement("button");
				remove.type = "button";
				remove.className = "btn btn-sm btn-outline-danger";
				remove.textContent = "−";
				remove.setAttribute("aria-label", tr('streetInspector.removeNamed', { name: labelText.toLocaleLowerCase(document.documentElement.lang) }));
				remove.addEventListener("click", () => {
					if (kind === "anchor") selectAnchor(segmentIndex);
					else selectControl(segmentIndex, controlIndex);
					deleteSelectedControl();
				});
				row.append(select, remove);
				controlsHost.append(row);
			};
			parts.forEach((part, segmentIndex) => {
				const heading = document.createElement("button");
				heading.type = "button";
				heading.className = "btn btn-sm btn-outline-secondary street-inspector-section";
				heading.textContent = tr('streetInspector.section', { number: segmentIndex + 1 });
				heading.setAttribute("aria-pressed", String(selectedSegmentIndex === segmentIndex && selectedAnchorIndex == null && selectedControlIndex == null));
				heading.addEventListener("click", () => {
					selectedSegmentIndex = segmentIndex;
					selectedAnchorIndex = null;
					selectedControlIndex = null;
					readModel(selected);
				});
				controlsHost.append(heading);
				part.controls.forEach((_, index) => {
					addRow(tr('streetInspector.control', { number: index + 1 }), "control", segmentIndex, index);
				});
				if (segmentIndex < parts.length - 1) addRow(tr('streetInspector.anchor', { number: segmentIndex + 1 }), "anchor", segmentIndex);
			});
		}
		const parts = isBezier(calle) ? sections(calle) : [];
		const point = selectedAnchorIndex != null ? parts[selectedAnchorIndex]?.end : parts[selectedSegmentIndex]?.controls[selectedControlIndex];
		selectedControlPanel.hidden =
			!point;
		if (!selectedControlPanel.hidden) {
			pointLabel.textContent = tr(selectedAnchorIndex != null ? 'streetInspector.selectedAnchor' : 'streetInspector.selectedControl');
			deleteControlButton.textContent = tr(selectedAnchorIndex != null ? 'streetInspector.deleteAnchor' : 'streetInspector.deleteControl');
		}
	};
	function show(calle) {
		if (selected !== calle) {
			const active = document.activeElement;
			if (active?.classList?.contains("street-inspector-strength"))
				active.blur();
			strengthFocused = false;
			selectedControlIndex = null;
			selectedSegmentIndex = null;
			selectedAnchorIndex = null;
			addChoice.hidden = true;
			for (const field of editable) {
				field.setCustomValidity("");
				field.removeAttribute("aria-invalid");
			}
		}
		selected = calle || null;
		window.uTurnControls.refresh();
		if (!selected) {
			inspector.hidden = true;
			return;
		}
		readModel(selected);
		inspector.hidden = false;
		error.textContent = "";
	}
	function fail(field, message) {
		error.textContent = message;
		field.setAttribute("aria-invalid", "true");
		field.setCustomValidity(message);
		return false;
	}
	function refresh() {
		window.renderizarCanvas?.();
		if (window.USE_PIXI && window.pixiApp?.sceneManager)
			window.pixiApp.sceneManager.renderAll();
	}
	function uniqueName(value) {
		return !(window.calles || []).some(
			(calle) =>
				calle !== selected &&
				calle.nombre.trim().toLocaleLowerCase() === value.toLocaleLowerCase(),
		);
	}
	function scaleCurve(street, factor) {
		const x = street.x,
			y = street.y;
		const move = (p) => ({ x: x + (p.x - x) * factor, y: y + (p.y - y) * factor });
		return candidateWithSections(street, sections(street).map((part) => ({ controls: part.controls.map(move), end: move(part.end) })));
	}
	// biome-ignore lint/complexity/noExcessiveCognitiveComplexity: Validation is intentionally centralized so commits share one atomic model-update path.
	function commit(field) {
		if (!selected || committing || !field) return true;
		committing = true;
		field.setCustomValidity("");
		field.removeAttribute("aria-invalid");
		error.textContent = "";
		const value = field.value.trim();
		const numeric = Number(value);
		try {
			if (isRoundabout(selected) && (field === fields.cells || field === fields.angle || field === fields.type)) {
				readModel(selected);
				return true;
			}
			if (field === fields.name) {
				if (!value) return fail(field, tr('streetInspector.errors.emptyName'));
				if (!uniqueName(value))
					return fail(field, tr('streetInspector.errors.duplicateName'));
				selected.nombre = value;
				selected.id = value;
				for (const id of ["selectCalle", "selectCalleEditor"]) {
					const selector = document.getElementById(id);
					const index = (window.calles || []).indexOf(selected);
					const option = selector?.querySelector(`option[value="${index}"]`);
					if (option) option.textContent = value;
				}
			} else if (
				field === fields.x ||
				field === fields.y ||
				field === fields.angle ||
				field === fields.endX ||
				field === fields.endY
			) {
				if (value === "" || !Number.isFinite(numeric))
					return fail(field, tr('streetInspector.errors.invalidNumber'));
				const prop =
					field === fields.angle
						? "angulo"
						: field === fields.x
							? "x"
							: field === fields.y
								? "y"
								: field === fields.endX
									? "endX"
									: "endY";
				if (numeric !== selected[prop]) window.streetEditPause?.();
				if (isBezier(selected) && numeric !== selected[prop]) {
					let candidate = candidateWithSections(selected, sections(selected));
					let transform = (p) => p;
					if (prop === "x" || prop === "y") {
						const dx = prop === "x" ? numeric - selected.x : 0,
							dy = prop === "y" ? numeric - selected.y : 0;
						candidate.x += dx;
						candidate.y += dy;
						transform = (p) => ({ x: p.x + dx, y: p.y + dy });
					} else if (prop === "angulo") {
						const a =
								((Number(selected.angulo || 0) - numeric) * Math.PI) / 180,
							ox = selected.x,
							oy = selected.y;
						const rotate = (p) => ({
							x: ox + (p.x - ox) * Math.cos(a) - (p.y - oy) * Math.sin(a),
							y: oy + (p.x - ox) * Math.sin(a) + (p.y - oy) * Math.cos(a),
						});
						candidate.angulo = numeric;
						transform = rotate;
					} else {
						const oldEnd = { x: selected.endX, y: selected.endY },
							newEnd = {
								x: prop === "endX" ? numeric : selected.endX,
								y: prop === "endY" ? numeric : selected.endY,
							};
						const sx =
								Math.abs(oldEnd.x - selected.x) > 1e-8
									? (newEnd.x - selected.x) / (oldEnd.x - selected.x)
									: 1,
							sy =
								Math.abs(oldEnd.y - selected.y) > 1e-8
									? (newEnd.y - selected.y) / (oldEnd.y - selected.y)
									: 1;
						transform = (p) => ({
							x: Math.abs(oldEnd.x - selected.x) > 1e-8
							? selected.x + (p.x - selected.x) * sx : p.x + newEnd.x - oldEnd.x,
							y: Math.abs(oldEnd.y - selected.y) > 1e-8
							? selected.y + (p.y - selected.y) * sy : p.y + newEnd.y - oldEnd.y,
						});
					}
					candidate = candidateWithSections(candidate, sections(candidate).map((part) => ({ controls: part.controls.map(transform), end: transform(part.end) })));
					if (!applyCurve(candidate))
						return fail(field, tr('streetInspector.errors.invalidCurve'));
					return true;
				}
				const old = selected[prop];
				selected[prop] = numeric;
				if (isRoundabout(selected) && !window.roundaboutStreet?.validate?.(selected)?.valid) {
					selected[prop] = old;
					return fail(field, tr('streetInspector.errors.invalidRoundabout'));
				}
				if (
					selected.esCurva &&
					window.streetBezier?.validate &&
					!window.streetBezier.validate(selected).valid
				) {
					selected[prop] = old;
					return fail(field, tr('streetInspector.errors.invalidCurve'));
				}
			} else if (field === fields.cells || field === fields.lanes) {
				if (
					!value ||
					!Number.isInteger(numeric) ||
					numeric < 1 ||
					(field === fields.cells && numeric > 2500)
				)
					return fail(field, tr('streetInspector.errors.invalidCells'));
				const cells =
					field === fields.cells ? numeric : Number(selected.tamano);
				const lanes =
					field === fields.lanes ? numeric : Number(selected.carriles);
				if (field === fields.lanes && numeric > 10)
					return fail(field, tr('streetInspector.errors.maxLanes'));
				if (isRoundabout(selected)) {
					const result = window.roundaboutStreet?.validate?.({ ...selected, carriles: lanes });
					if (!result?.valid) return fail(field, geometryErrorMessage(result?.reason, 'streetInspector.errors.invalidRoundabout'));
					window.streetEditPause?.();
					window.editorCalles?.aplicarNuevasDimensiones?.(selected, result.cells, lanes);
					readModel(selected);
					refresh();
					return true;
				}
				if (field === fields.cells && isBezier(selected)) {
					const currentGeometry = window.streetBezier.validate(selected);
					if (!currentGeometry.valid || !currentGeometry.cells)
						return fail(field, geometryErrorMessage(currentGeometry.reason, 'streetInspector.errors.invalidCurve'));
					const candidate = scaleCurve(
						selected,
						numeric / currentGeometry.cells,
					);
					candidate.tamano = numeric;
					if (!applyCurve(candidate))
						return fail(field, tr('streetInspector.errors.cellCountUnsupported'));
					return true;
				}
				if (field === fields.lanes && isBezier(selected)) {
					const proposed = { ...selected, carriles: lanes };
					const result = window.streetBezier.validate(proposed);
					if (!result.valid)
						return fail(field, geometryErrorMessage(result.reason, 'streetInspector.errors.invalidCurve'));
					window.streetEditPause?.();
					if (result.cells !== selected.tamano || lanes !== selected.carriles) {
						if (window.editorCalles?.aplicarNuevasDimensiones) {
							window.editorCalles.aplicarNuevasDimensiones(
								selected,
								result.cells,
								lanes,
							);
						} else {
							selected.arreglo = Array.from({ length: lanes }, (_, lane) =>
								Array.from(
									{ length: result.cells },
									(_, index) => selected.arreglo?.[lane]?.[index] ?? 0,
								),
							);
							selected.celulasEsperando = Array.from(
								{ length: lanes },
								(_, lane) =>
									Array.from(
										{ length: result.cells },
										(_, index) =>
											selected.celulasEsperando?.[lane]?.[index] ?? false,
									),
							);
							selected.laneDirections = Array.from({ length: lanes }, (_, lane) => selected.laneDirections?.[lane] === -1 ? -1 : 1);
							selected.laneGenerationEnabled = Array.from({ length: lanes }, (_, lane) => selected.laneGenerationEnabled?.[lane] !== false);
						}
					}
					selected.tamano = result.cells;
					selected.carriles = lanes;
					refresh();
					readModel(selected);
					return true;
				}
				if (window.editorCalles?.aplicarNuevasDimensiones) {
					if (cells !== selected.tamano || lanes !== selected.carriles)
						window.streetEditPause?.();
					window.editorCalles.aplicarNuevasDimensiones(selected, cells, lanes);
				} else {
					selected.tamano = cells;
					selected.carriles = lanes;
					selected.arreglo = Array.from({ length: lanes }, (_, i) =>
						Array.from(
							{ length: cells },
							(_, j) => selected.arreglo?.[i]?.[j] ?? 0,
						),
					);
					selected.celulasEsperando = Array.from({ length: lanes }, (_, i) =>
						Array.from(
							{ length: cells },
							(_, j) => selected.celulasEsperando?.[i]?.[j] ?? false,
						),
					);
					selected.laneDirections = Array.from({ length: lanes }, (_, lane) => selected.laneDirections?.[lane] === -1 ? -1 : 1);
					selected.laneGenerationEnabled = Array.from({ length: lanes }, (_, lane) => selected.laneGenerationEnabled?.[lane] !== false);
				}
			} else if (field === fields.radius) {
				if (value === "" || !Number.isFinite(numeric)) return fail(field, tr('streetInspector.errors.invalidRadius'));
				const result = window.roundaboutStreet?.validate?.({ ...selected, innerRadius: numeric });
				if (!result?.valid) return fail(field, geometryErrorMessage(result?.reason, 'streetInspector.errors.invalidRadiusGeometry'));
				if (numeric !== selected.innerRadius) {
					window.streetEditPause?.();
					window.editorCalles?.aplicarNuevasDimensiones?.(selected, result.cells, selected.carriles);
					selected.innerRadius = numeric;
				}
			} else if (field === fields.type) {
				if (!["generador", "conexion", "devorador"].includes(value))
					return fail(field, tr('streetInspector.errors.invalidType'));
				if (value !== selected.tipo) window.streetEditPause?.();
				if (value === "generador" && selected.tipo !== "generador")
					selected.probabilidadGeneracion = 0.5;
				if (value !== "generador") selected.probabilidadGeneracion = 0;
				selected.tipo = value;
				generationRow.hidden = value !== "generador";
			} else {
				if (
					value === "" ||
					!Number.isFinite(numeric) ||
					numeric < 0 ||
					numeric > 100
				)
					return fail(field, tr('streetInspector.errors.invalidProbability'));
				if (field === fields.generation)
					selected.probabilidadGeneracion = numeric / 100;
				else selected.probabilidadSaltoDeCarril = numeric / 100;
			}
			refresh();
			readModel(selected);
			return true;
		} finally {
			committing = false;
		}
	}
	editable.forEach((field) => {
		field.addEventListener("focus", () => {
			focusedField = field;
		});
		field.addEventListener("keydown", (event) => {
			if (event.key === "Enter") {
				event.preventDefault();
				if (commit(field)) field.blur();
			}
			if (event.key === "Escape") {
				readModel(selected);
				field.blur();
				error.textContent = "";
			}
		});
		field.addEventListener("blur", () => {
			commit(field);
			if (focusedField === field) focusedField = null;
		});
		field.addEventListener("input", () => {
			field.setCustomValidity("");
			field.removeAttribute("aria-invalid");
			error.textContent = "";
		});
	});
	fields.type.addEventListener("change", () => commit(fields.type));
	window.streetInspector = {
		finishFocusedEdit() {
			if (strengthFocused) {
				const input = document.activeElement;
				if (input?.classList?.contains("street-inspector-strength"))
					return commitCurveStrength(input, selected);
			}
			if (focusedField) return commit(focusedField);
			return true;
		},
		refresh() {
			if (selected && !focusedField && !strengthFocused) readModel(selected);
		},
		getSelected() {
			return selected;
		},
		selectControl(index) {
			selectControl(...arguments);
		},
		selectAnchor(index) {
			selectAnchor(index);
		},
		getSelectedControlIndex() {
			return selectedSegmentIndex === 0 && selectedAnchorIndex == null ? selectedControlIndex : null;
		},
		getSelectedHandleKind() {
			if (selectedAnchorIndex != null) return `anchor:${selectedAnchorIndex}`;
			if (selectedControlIndex != null) return `control:${selectedSegmentIndex}:${selectedControlIndex}`;
			return null;
		},
		setGeometryError(message) {
			error.textContent = message || "";
		},
		geometryErrorMessage(reason, fallbackKey) {
			return geometryErrorMessage(reason, fallbackKey);
		},
	};
	function selectControl(segmentIndex, index = undefined) {
		if (index === undefined) [segmentIndex, index] = [0, segmentIndex];
		if (!isBezier(selected) || !sections(selected)[segmentIndex]?.controls[index]) return;
		selectedSegmentIndex = segmentIndex;
		selectedAnchorIndex = null;
		selectedControlIndex = index;
		readModel(selected);
	}
	function selectAnchor(index) {
		if (!isBezier(selected) || index < 0 || index >= sections(selected).length - 1) return;
		selectedAnchorIndex = index;
		selectedSegmentIndex = index;
		selectedControlIndex = null;
		readModel(selected);
	}
	function applyCurve(candidate, before = selected) {
		const result = window.streetBezier?.validate?.(candidate);
		if (!result?.valid || !Number.isInteger(result.cells) || result.cells < 1) {
			return false;
		}
		candidate.tamano = result.cells;
		window.streetEditPause?.();
		if (candidate.tamano !== before.tamano)
			window.editorCalles?.aplicarNuevasDimensiones?.(
				before,
				candidate.tamano,
				before.carriles,
			);
		for (const key of [
			"esCurva",
			"bezierGeometry",
			"x",
			"y",
			"angulo",
			"tamano",
			"endX",
			"endY",
			"bezierControls",
			"bezierSegments",
		]) {
			if (key === "bezierSegments" && !Array.isArray(candidate.bezierSegments)) delete before.bezierSegments;
			else before[key] = candidate[key];
		}
		// Once converted, legacy angle-offset vertices must not overlay or intercept
		// the independently editable exterior Bezier controls.
		if (candidate.bezierGeometry) before.vertices = [];
		window.streetGeometryEditor?.setInvalidPreview?.(false);
		window.streetGeometryEditor?.refresh?.();
		refresh();
		readModel(before);
		return true;
	}
	function deleteSelectedControl() {
		if (!isBezier(selected) || (selectedControlIndex == null && selectedAnchorIndex == null)) return;
		const parts = sections(selected);
		if (selectedAnchorIndex != null) {
			const index = selectedAnchorIndex;
			// The removed corner must not survive as an off-path control: two
			// straight legs become one straight leg after removing their anchor.
			parts.splice(index, 2, {
				controls: [...parts[index].controls, ...parts[index + 1].controls],
				end: { ...parts[index + 1].end },
			});
		} else parts[selectedSegmentIndex].controls.splice(selectedControlIndex, 1);
		const candidate = candidateWithSections(selected, parts);
		if (applyCurve(candidate)) {
			selectedAnchorIndex = null;
			selectedSegmentIndex = Math.min(selectedSegmentIndex ?? 0, parts.length - 1);
			selectedControlIndex = null;
			readModel(selected);
		} else
			error.textContent =
				tr('streetInspector.errors.deletePoint');
	}
	deleteControlButton?.addEventListener("click", deleteSelectedControl);
	document.getElementById("streetInspectorDeleteStreet")?.addEventListener("click", () => {
		if (selected && window.calles?.includes(selected)) {
			window.calleSeleccionada = selected;
			window.eliminarObjetoSeleccionado?.();
		}
	});
	document.addEventListener("street-deleted", (event) => {
		if (selected === event.detail?.calle) show(null);
	});
	addControlButton?.addEventListener("click", () => {
		if (!selected || (selected.esCurva && !isBezier(selected))) return;
		addChoice.hidden = !addChoice.hidden;
		if (!addChoice.hidden) document.getElementById("streetInspectorChooseBezier")?.focus();
	});
	document.getElementById("streetInspectorCancelAdd")?.addEventListener("click", () => {
		addChoice.hidden = true;
		addControlButton.focus();
	});
	addChoice?.addEventListener("keydown", (event) => {
		if (event.key !== "Escape") return;
		event.preventDefault();
		addChoice.hidden = true;
		addControlButton.focus();
	});
	function initialCandidate() {
		if (!selected || (selected.esCurva && !isBezier(selected))) return;
		const before = selected;
		const straightEndX =
			before.x +
			before.tamano *
				(Number(window.celda_tamano) || 5) *
				Math.cos(((before.angulo || 0) * Math.PI) / 180);
		const straightEndY =
			before.y -
			before.tamano *
				(Number(window.celda_tamano) || 5) *
				Math.sin(((before.angulo || 0) * Math.PI) / 180);
		return isBezier(before) ? candidateWithSections(before, sections(before)) : candidateWithSections(before, [{ controls: [], end: { x: straightEndX, y: straightEndY } }]);
	}
	// Degree elevation preserves the selected section's entire curve.
	document.getElementById("streetInspectorChooseBezier")?.addEventListener("click", () => {
		addChoice.hidden = true;
		const candidate = initialCandidate();
		if (!candidate) return;
		const parts = sections(candidate);
		const index = sectionIndex(parts);
		const start = index ? parts[index - 1].end : { x: candidate.x, y: candidate.y };
		const points = [
			start,
			...parts[index].controls,
			parts[index].end,
		];
		const degree = points.length - 1;
		const elevated = [];
		for (let i = 1; i <= degree; i++) {
			const t = i / (degree + 1),
				a = points[i - 1],
				b = points[i];
			elevated.push({ x: t * a.x + (1 - t) * b.x, y: t * a.y + (1 - t) * b.y });
		}
		parts[index].controls = elevated;
		if (applyCurve(candidateWithSections(candidate, parts))) {
			selectedSegmentIndex = index;
			selectedAnchorIndex = null;
			selectedControlIndex = elevated.length - 1;
			readModel(selected);
			window.streetGeometryEditor?.refresh?.();
		}
	});
	document.getElementById("streetInspectorChooseAnchor")?.addEventListener("click", () => {
		addChoice.hidden = true;
		const candidate = initialCandidate();
		if (!candidate) return;
		const parts = sections(candidate);
		const index = sectionIndex(parts);
		const split = window.streetBezier?.splitSegment?.(candidate, index, 0.5);
		if (!Array.isArray(split) || split.length !== parts.length + 1) {
			error.textContent = tr('streetInspector.errors.splitSection');
			return;
		}
		if (applyCurve(candidateWithSections(candidate, split, true))) selectAnchor(index);
		else error.textContent = tr('streetInspector.errors.invalidCurve');
	});
	document.addEventListener(
		"keydown",
		(event) => {
			if (event.key !== "Delete") return;
			if (event.target.matches?.("input,textarea,select")) return;
			// A selected Bezier anchor/control keeps priority so Supr still
			// removes individual curve points instead of the whole street.
			if (isBezier(selected) && (selectedControlIndex != null || selectedAnchorIndex != null)) {
				event.preventDefault();
				event.stopImmediatePropagation();
				deleteSelectedControl();
				return;
			}
			if (!selected || !window.calles?.includes(selected)) return;
			event.preventDefault();
			event.stopImmediatePropagation();
			window.calleSeleccionada = selected;
			// Supr/Delete is the one-keystroke street deletion path: no dialog.
			window.eliminarObjetoSeleccionado?.({ confirmar: false });
		},
		true,
	);

	function updateDrawButton() {
		const active = Boolean(window.drawStreetTool?.isActive?.());
		button.setAttribute("aria-pressed", String(active));
		button.classList.toggle("active", active);
	}
	button.addEventListener("click", () => {
		const tool = window.drawStreetTool;
		if (!tool) return;
		if (tool.isActive()) tool.deactivate();
		else tool.activate();
		updateDrawButton();
	});
	closeButton?.addEventListener("click", () => {
		for (const id of ["selectCalleEditor", "selectCalle"]) {
			const selector = document.getElementById(id);
			if (selector) {
				selector.value = "";
				selector.dispatchEvent(new Event("change", { bubbles: true }));
			}
		}
		window.calleSeleccionada = null;
		show(null);
	});
	document.addEventListener("street-drawn", (event) =>
		show(event.detail?.calle),
	);
	document
		.getElementById("selectCalle")
		?.addEventListener("change", () => show(window.calleSeleccionada));
	document
		.getElementById("selectCalleEditor")
		?.addEventListener("change", () =>
			window.setTimeout(() => show(window.calleSeleccionada), 0),
		);
	const syncSelection = (event) => {
		if (inspector.contains(event.target)) return;
		window.setTimeout(() => show(window.calleSeleccionada), 0);
	};
	document.addEventListener("pointerup", syncSelection, true);
	canvas?.addEventListener("click", syncSelection, true);
	document.addEventListener("click", (event) => {
		if (event.target !== canvas) updateDrawButton();
	});
	updateDrawButton();
})();
