// ==================== CONSTRUCTOR DE SIMULACIONES ====================
// Sistema para crear, editar, guardar y cargar simulaciones personalizadas

// Variables globales del constructor
const modoConstructor = false;
let simulacionActual = {
    nombre: tr('mapConstructor.defaultSimulationName'),
    calles: [],
    conexiones: [],
    edificios: []
};
let simulationVersion = 0;

window.referenceImage = null;
let referenceImageRequest = 0;

function redrawReferenceImage() {
    if (window.USE_PIXI && window.pixiApp?.sceneManager) {
        window.pixiApp.sceneManager.renderAll();
    }
    if (window.renderizarCanvas) window.renderizarCanvas();
}

function referenceViewport() {
    const canvas = document.getElementById('simuladorCanvas');
    const scale = Number(window.escala) || 1;
    return {
        scale,
        width: (canvas?.clientWidth || window.innerWidth) / scale,
        height: (canvas?.clientHeight || window.innerHeight) / scale,
        offsetX: Number(window.offsetX) || 0,
        offsetY: Number(window.offsetY) || 0
    };
}

function pendingLinkedReference(url, previous, display) {
    const view = referenceViewport();
    return {
        url, x: previous?.x ?? -view.offsetX / view.scale + (view.width - 160) / 2,
        y: previous?.y ?? -view.offsetY / view.scale + (view.height - 90) / 2,
        width: previous?.width ?? 160, height: previous?.height ?? 90,
        rotation: Number.isFinite(previous?.rotation) ? previous.rotation : 0,
        ...display, unavailable: true
    };
}

function placedReference(source, image, previous, savedPlacement, display) {
    if (previous && Number.isFinite(previous.x) && Number.isFinite(previous.y) &&
        Number.isFinite(previous.width) && Number.isFinite(previous.height)) {
        // Saved maps keep exact geometry. Replacements fit inside the old bounds;
        // a broken link retains its bounds because its intrinsic size is unknown.
        const retainBounds = savedPlacement || previous.unavailable;
        const fit = Math.min(previous.width / image.naturalWidth, previous.height / image.naturalHeight);
        const width = retainBounds ? previous.width : image.naturalWidth * fit;
        const height = retainBounds ? previous.height : image.naturalHeight * fit;
        return {
            ...source, x: previous.x + (previous.width - width) / 2,
            y: previous.y + (previous.height - height) / 2, width, height, image,
            rotation: Number.isFinite(previous.rotation) ? previous.rotation : 0, ...display
        };
    }
    const view = referenceViewport();
    const fit = Math.min(view.width * 0.8 / image.naturalWidth, view.height * 0.8 / image.naturalHeight);
    const width = image.naturalWidth * fit;
    const height = image.naturalHeight * fit;
    return {
        ...source, x: -view.offsetX / view.scale + (view.width - width) / 2,
        y: -view.offsetY / view.scale + (view.height - height) / 2, width, height, image,
        rotation: 0, ...display
    };
}

function loadReferenceImage(source, linked) {
    const image = new Image();
    // Permite exportar los enlaces autorizados sin contaminar el lienzo.
    if (linked) image.crossOrigin = 'anonymous';
    return new Promise((resolve, reject) => {
        image.onload = () => resolve(image);
        image.onerror = () => reject(new Error(tr('referenceImage.loadFailed')));
        image.src = source;
    });
}

function referenceInput(data) {
    const dataUrl = typeof data === 'string' ? data : data.dataUrl;
    const url = typeof data === 'object' ? data.url : null;
    if (!dataUrl && !url) throw new Error(tr('referenceImage.missingData'));
    if (url && !/^https?:\/\//i.test(url)) throw new Error(tr('referenceImage.invalidUrl'));
    const savedPlacement = typeof data === 'object' &&
        Number.isFinite(data.x) && Number.isFinite(data.y) &&
        Number.isFinite(data.width) && Number.isFinite(data.height);
    const previous = savedPlacement ? data : window.referenceImage;
    const display = {
        visible: previous?.visible !== false,
        opacity: Number.isFinite(previous?.opacity) ? Math.max(0, Math.min(1, previous.opacity)) : (savedPlacement ? 1 : 0.7),
        locked: previous?.locked === true
    };
    return { dataUrl, url, savedPlacement, previous, display };
}

window.setReferenceImage = async function (data) {
    const request = ++referenceImageRequest;
    if (data == null) {
        window.referenceImage = null;
        window.referenceImageEditor?.sync();
        redrawReferenceImage();
        return;
    }

    const { dataUrl, url, savedPlacement, previous, display } = referenceInput(data);
    // Publish the link before loading it: a failed request must still have a
    // map-space location and remain serializable/replacable.
    if (url) {
        window.referenceImage = pendingLinkedReference(url, previous, display);
        window.referenceImageEditor?.select();
        redrawReferenceImage();
    }
    let image;
    try {
        image = await loadReferenceImage(url || dataUrl, Boolean(url));
    } catch (error) {
        if (!url) throw error;
        return; // The linked reference and its marker remain at the saved position.
    }
    if (request !== referenceImageRequest) return; // A newer selection won the race.
    window.referenceImage = placedReference(url ? { url } : { dataUrl }, image, previous, savedPlacement, display);
    window.referenceImageEditor?.select();
    redrawReferenceImage();
};

// Variables para manejar event handlers y evitar duplicados
let handlerNuevaConexion = null;
let handlerNuevoEdificio = null;

// ==================== INICIALIZACIÓN ====================

function inicializarConstructor() {
    console.log("🏗️ Constructor de simulaciones inicializado");

    // Poblar selector de edificios si existen
    if (window.edificios) {
        const selectEdificio = document.getElementById('selectEdificio');
        if (selectEdificio) {
            window.edificios.forEach((edificio, index) => {
                const option = document.createElement('option');
                option.value = index;
                option.textContent = edificio.label || tr('buildingInspector.defaultName', { number: index + 1 });
                selectEdificio.appendChild(option);
            });
        }
    }

    configurarEventosConstructor();
}

// ==================== CONFIGURACIÓN DE EVENTOS ====================

function configurarEventosConstructor() {
    document.getElementById('inputImagenReferencia')?.addEventListener('change', async event => {
        const file = event.target.files?.[0];
        if (!file) return;
        try {
            const dataUrl = await new Promise((resolve, reject) => {
                const reader = new FileReader();
                reader.onload = () => resolve(reader.result);
                reader.onerror = () => reject(new Error(tr('referenceImage.fileReadFailed')));
                reader.readAsDataURL(file);
            });
            await window.setReferenceImage({ dataUrl });
        } catch (error) {
            window.fluviNotify.error('referenceImage.uploadFailed', { reason: error.message });
        } finally {
            event.target.value = '';
        }
    });
    document.getElementById('btnAgregarUrlImagenReferencia')?.addEventListener('click', async () => {
        const input = document.getElementById('inputUrlImagenReferencia');
        const url = input.value.trim();
        try {
            await window.setReferenceImage({ url });
        } catch (error) {
            window.fluviNotify.error('referenceImage.linkFailed', { reason: error.message });
        }
    });
    document.getElementById('btnEliminarImagenReferencia')?.addEventListener('click', () => window.setReferenceImage(null));
    // Botón Agregar Calle
    const btnAgregarCalle = document.getElementById('btnAgregarCalle');
    if (btnAgregarCalle) {
        btnAgregarCalle.addEventListener('click', mostrarDialogoNuevaCalle);
    }

    // Botón Agregar Conexión
    const btnAgregarConexion = document.getElementById('btnAgregarConexion');
    if (btnAgregarConexion) {
        btnAgregarConexion.addEventListener('click', mostrarDialogoNuevaConexion);
    }

    // Botón Guardar Simulación
    const btnGuardarSimulacion = document.getElementById('btnGuardarSimulacion');
    if (btnGuardarSimulacion) {
        btnGuardarSimulacion.addEventListener('click', guardarSimulacion);
    }

    // Botón Cargar Simulación
    const btnCargarSimulacion = document.getElementById('btnCargarSimulacion');
    if (btnCargarSimulacion) {
        btnCargarSimulacion.addEventListener('click', () => {
            document.getElementById('inputCargarSimulacion').click();
        });
    }

    // Input file para cargar
    const inputCargarSimulacion = document.getElementById('inputCargarSimulacion');
    if (inputCargarSimulacion) {
        inputCargarSimulacion.addEventListener('change', cargarSimulacion);
    }

    // Botón Nueva Simulación
    const btnNuevaSimulacion = document.getElementById('btnNuevaSimulacion');
    if (btnNuevaSimulacion) {
        btnNuevaSimulacion.addEventListener('click', nuevaSimulacion);
    }

    // Botón Eliminar Objeto (calle o edificio)
    const btnEliminarObjeto = document.getElementById('btnEliminarObjeto');
    if (btnEliminarObjeto) {
        btnEliminarObjeto.addEventListener('click', eliminarObjetoSeleccionado);
    }

    // Botón Mostrar Lista de Conexiones
    const btnMostrarListaConexiones = document.getElementById('btnMostrarListaConexiones');
    if (btnMostrarListaConexiones) {
        btnMostrarListaConexiones.addEventListener('click', toggleListaConexiones);
    }

    // NOTA: Los botones de métricas (CSV, JSON, Limpiar) son manejados por graficas.js
    // para evitar duplicación de event listeners

}

// ==================== DIÁLOGO NUEVA CALLE ====================

function mostrarDialogoNuevaCalle() {
    // Mostrar el modal
    const modal = new bootstrap.Modal(document.getElementById('modalNuevaCalle'));
    modal.show();

    // Configurar visibilidad del campo de probabilidad de generación según el tipo
    const selectTipoCalle = document.getElementById('selectTipoCalle');
    const campoGeneracionModal = document.getElementById('campoGeneracionModal');
    const inputProbGenCalle = document.getElementById('inputProbGenCalle');

    // Función para mostrar/ocultar el campo según el tipo
    function actualizarVisibilidadCampoGeneracion() {
        const tipoSeleccionado = selectTipoCalle.value;
        if (tipoSeleccionado === 'GENERADOR') {
            campoGeneracionModal.style.display = 'block';
            inputProbGenCalle.required = true;
        } else {
            campoGeneracionModal.style.display = 'none';
            inputProbGenCalle.required = false;
            inputProbGenCalle.value = '0'; // Resetear a 0 para tipos que no generan
        }
    }

    // Ejecutar al cargar para establecer estado inicial
    actualizarVisibilidadCampoGeneracion();

    // Event listener para cambios en el selector de tipo
    selectTipoCalle.addEventListener('change', actualizarVisibilidadCampoGeneracion);

    // Configurar evento del botón confirmar (solo una vez)
    const btnConfirmar = document.getElementById('btnConfirmarNuevaCalle');
    const nuevoHandler = () => {
        // Obtener referencias a los inputs
        const inputNombre = document.getElementById('inputNombreCalle');
        const inputTamano = document.getElementById('inputTamanoCalle');
        const inputCarriles = document.getElementById('inputCarrilesCalle');
        const inputX = document.getElementById('inputXCalle');
        const inputY = document.getElementById('inputYCalle');
        const inputAngulo = document.getElementById('inputAnguloCalle');
        const inputProbGen = document.getElementById('inputProbGenCalle');
        const inputProbSalto = document.getElementById('inputProbSaltoCalle');

        // Obtener valores
        const nombre = inputNombre.value.trim();
        const tamano = parseInt(inputTamano.value);
        const tipo = document.getElementById('selectTipoCalle').value;
        const carriles = parseInt(inputCarriles.value);
        const x = parseFloat(inputX.value);
        const y = parseFloat(inputY.value);
        const angulo = parseFloat(inputAngulo.value);
        let probGen = parseFloat(inputProbGen.value); // let en lugar de const porque puede ser reasignada
        const probSalto = parseFloat(inputProbSalto.value);

        // Flag para validación
        let isValid = true;

        // Validar nombre (solo letras, números, espacios, guiones y puntos)
        const nombreRegex = /^[a-zA-Z0-9áéíóúÁÉÍÓÚñÑ\s\-.]+$/;
        if (!nombre || nombre === '') {
            inputNombre.classList.add('is-invalid');
            fluviNotify.error('notifications.streetEditor.nameRequired');
            isValid = false;
        } else if (!nombreRegex.test(nombre)) {
            inputNombre.classList.add('is-invalid');
            fluviNotify.error('notifications.streetEditor.nameInvalid');
            isValid = false;
        } else {
            inputNombre.classList.remove('is-invalid');
        }

        // Validar tamaño (1-2500)
        if (isNaN(tamano) || tamano < 1 || tamano > 2500) {
            inputTamano.classList.add('is-invalid');
            fluviNotify.error('notifications.streetEditor.sizeRange');
            isValid = false;
        } else {
            inputTamano.classList.remove('is-invalid');
        }

        // Validar carriles (1-10)
        if (isNaN(carriles) || carriles < 1 || carriles > 10) {
            inputCarriles.classList.add('is-invalid');
            fluviNotify.error('notifications.streetEditor.lanesRange');
            isValid = false;
        } else {
            inputCarriles.classList.remove('is-invalid');
        }

        // Validar posiciones X, Y
        if (isNaN(x)) {
            inputX.classList.add('is-invalid');
            fluviNotify.error('notifications.streetEditor.positionXInvalid');
            isValid = false;
        } else {
            inputX.classList.remove('is-invalid');
        }

        if (isNaN(y)) {
            inputY.classList.add('is-invalid');
            fluviNotify.error('notifications.streetEditor.positionYInvalid');
            isValid = false;
        } else {
            inputY.classList.remove('is-invalid');
        }

        // Validar ángulo (0-360)
        if (isNaN(angulo) || angulo < 0 || angulo > 360) {
            inputAngulo.classList.add('is-invalid');
            fluviNotify.error('notifications.streetEditor.angleRange');
            isValid = false;
        } else {
            inputAngulo.classList.remove('is-invalid');
        }

        // Validar probabilidad de generación (0-100) - SOLO para tipo GENERADOR
        if (tipo === 'GENERADOR') {
            if (isNaN(probGen) || probGen < 0 || probGen > 100) {
                inputProbGen.classList.add('is-invalid');
                fluviNotify.error('notifications.simulation.generationRange');
                isValid = false;
            } else {
                inputProbGen.classList.remove('is-invalid');
            }
        } else {
            // Para tipos CONEXION y DEVORADOR, establecer probabilidad en 0
            probGen = 0;
            inputProbGen.classList.remove('is-invalid');
        }

        // Validar probabilidad de salto (0-100)
        if (isNaN(probSalto) || probSalto < 0 || probSalto > 100) {
            inputProbSalto.classList.add('is-invalid');
            fluviNotify.error('notifications.simulation.laneChangeRange');
            isValid = false;
        } else {
            inputProbSalto.classList.remove('is-invalid');
        }

        // Si hay errores de validación, no continuar
        if (!isValid) {
            return;
        }

        // Convertir probabilidades de porcentaje (0-100) a decimal (0-1)
        const probGenDecimal = probGen / 100;
        const probSaltoDecimal = probSalto / 100;

        // Agregar calle
        agregarCalle(nombre, tamano, tipo, x, y, angulo, probGenDecimal, carriles, probSaltoDecimal);

        // Cerrar modal
        modal.hide();

        // Limpiar formulario y validaciones
        inputNombre.value = '';
        inputNombre.classList.remove('is-invalid');
        inputTamano.value = '100';
        inputTamano.classList.remove('is-invalid');
        inputCarriles.value = '3';
        inputCarriles.classList.remove('is-invalid');
        inputX.value = '500';
        inputX.classList.remove('is-invalid');
        inputY.value = '500';
        inputY.classList.remove('is-invalid');
        inputAngulo.value = '0';
        inputAngulo.classList.remove('is-invalid');
        inputProbGen.value = '50';
        inputProbGen.classList.remove('is-invalid');
        inputProbSalto.value = '2';
        inputProbSalto.classList.remove('is-invalid');

        // Remover listener
        btnConfirmar.removeEventListener('click', nuevoHandler);
    };

    btnConfirmar.removeEventListener('click', nuevoHandler);
    btnConfirmar.addEventListener('click', nuevoHandler);

    // ==================== VALIDACIÓN EN TIEMPO REAL ====================

    // Validar nombre en tiempo real
    const inputNombre = document.getElementById('inputNombreCalle');
    const nombreRegex = /^[a-zA-Z0-9áéíóúÁÉÍÓÚñÑ\s\-.]+$/;
    inputNombre.addEventListener('input', function() {
        const valor = this.value.trim();
        if (valor === '' || !nombreRegex.test(valor)) {
            this.classList.add('is-invalid');
        } else {
            this.classList.remove('is-invalid');
        }
    });

    // Validar tamaño en tiempo real (1-2500)
    const inputTamano = document.getElementById('inputTamanoCalle');
    inputTamano.addEventListener('input', function() {
        const valor = parseInt(this.value);
        if (isNaN(valor) || valor < 1 || valor > 2500) {
            this.classList.add('is-invalid');
        } else {
            this.classList.remove('is-invalid');
        }
    });

    // Validar carriles en tiempo real (1-10)
    const inputCarriles = document.getElementById('inputCarrilesCalle');
    inputCarriles.addEventListener('input', function() {
        const valor = parseInt(this.value);
        if (isNaN(valor) || valor < 1 || valor > 10) {
            this.classList.add('is-invalid');
        } else {
            this.classList.remove('is-invalid');
        }
    });

    // Validar ángulo en tiempo real (0-360)
    const inputAngulo = document.getElementById('inputAnguloCalle');
    inputAngulo.addEventListener('input', function() {
        const valor = parseFloat(this.value);
        if (isNaN(valor) || valor < 0 || valor > 360) {
            this.classList.add('is-invalid');
        } else {
            this.classList.remove('is-invalid');
        }
    });

    // Validar probabilidad de generación en tiempo real (0-100)
    const inputProbGen = document.getElementById('inputProbGenCalle');
    inputProbGen.addEventListener('input', function() {
        const valor = parseFloat(this.value);
        if (isNaN(valor) || valor < 0 || valor > 100) {
            this.classList.add('is-invalid');
        } else {
            this.classList.remove('is-invalid');
        }
    });

    // Validar probabilidad de salto en tiempo real (0-100)
    const inputProbSalto = document.getElementById('inputProbSaltoCalle');
    inputProbSalto.addEventListener('input', function() {
        const valor = parseFloat(this.value);
        if (isNaN(valor) || valor < 0 || valor > 100) {
            this.classList.add('is-invalid');
        } else {
            this.classList.remove('is-invalid');
        }
    });

    // Corrección automática al perder el foco
    inputTamano.addEventListener('blur', function() {
        let valor = parseInt(this.value);
        if (!isNaN(valor)) {
            if (valor < 1) valor = 1;
            if (valor > 2500) valor = 2500;
            this.value = valor;
            this.classList.remove('is-invalid');
        }
    });

    inputCarriles.addEventListener('blur', function() {
        let valor = parseInt(this.value);
        if (!isNaN(valor)) {
            if (valor < 1) valor = 1;
            if (valor > 10) valor = 10;
            this.value = valor;
            this.classList.remove('is-invalid');
        }
    });

    inputAngulo.addEventListener('blur', function() {
        let valor = parseFloat(this.value);
        if (!isNaN(valor)) {
            if (valor < 0) valor = 0;
            if (valor > 360) valor = 360;
            this.value = valor;
            this.classList.remove('is-invalid');
        }
    });

    inputProbGen.addEventListener('blur', function() {
        let valor = parseFloat(this.value);
        if (!isNaN(valor)) {
            if (valor < 0) valor = 0;
            if (valor > 100) valor = 100;
            this.value = Math.round(valor); // Redondear a número entero
            this.classList.remove('is-invalid');
        }
    });

    inputProbSalto.addEventListener('blur', function() {
        let valor = parseFloat(this.value);
        if (!isNaN(valor)) {
            if (valor < 0) valor = 0;
            if (valor > 100) valor = 100;
            this.value = Math.round(valor); // Redondear a número entero
            this.classList.remove('is-invalid');
        }
    });
}

// ==================== AGREGAR CALLE ====================

function agregarCalle(nombre, tamano, tipo, x, y, angulo, probabilidadGeneracion, carriles, probabilidadSaltoDeCarril, silencioso = false) {
    // Mapear tipo string a constante
    const TIPOS = {
        GENERADOR: "generador",
        CONEXION: "conexion",
        DEVORADOR: "devorador"
    };

    const tipoMapeado = TIPOS[tipo] || TIPOS.CONEXION;

    // Crear calle usando la función existente
    if (typeof window.crearCalle === 'function') {
        const calle = window.crearCalle(
            nombre,
            tamano,
            tipoMapeado,
            x,
            y,
            angulo,
            probabilidadGeneracion,
            carriles,
            probabilidadSaltoDeCarril
        );

        // Agregar a simulación actual
        simulacionActual.calles.push({
            nombre,
            tamano,
            tipo,
            x,
            y,
            angulo,
            probabilidadGeneracion,
            carriles,
            probabilidadSaltoDeCarril
        });

        // Actualizar selector
        actualizarSelectorCalles();

        // Renderizar en PixiJS si está activo
        if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
            if (calle.esCurva) {
                window.pixiApp.sceneManager.calleRenderer?.renderCalleCurva(calle);
            } else {
                window.pixiApp.sceneManager.calleRenderer?.renderCalleRecta(calle);
            }
            // Actualizar etiquetas cuando se agrega una calle
            window.pixiApp.sceneManager.refreshEtiquetas();
        }

        // Renderizar Canvas 2D si existe
        if (window.renderizarCanvas) {
            window.renderizarCanvas();
        }

        console.log(`✅ Calle "${nombre}" agregada a la simulación`);

        return true;
    } else {
        console.error("❌ Función crearCalle no disponible");
        if (!silencioso) {
            fluviNotify.error('notifications.streetEditor.createFailed');
        }
        return false;
    }
}

// ==================== DIÁLOGO NUEVA CONEXIÓN ====================

// ========== FUNCIONES DE VALIDACIÓN GLOBALES ==========

// Función para validar si ya existe una conexión duplicada
function validarConexionDuplicada(origenIdx, carrilOrigen, destinoIdx, carrilDestino) {
    if (!window.conexiones) return false;

    // Buscar conexión duplicada exacta
    const duplicada = window.conexiones.find(conn => {
        return conn.origen === window.calles[origenIdx] &&
               conn.destino === window.calles[destinoIdx] &&
               conn.carrilOrigen === carrilOrigen &&
               conn.carrilDestino === carrilDestino;
    });

    return duplicada !== undefined;
}

// Función para validar que no haya carriles destino duplicados
function validarCarrilesUnicos() {
    const selectDestino = document.getElementById('selectCalleDestino');
    const destinoIdx = parseInt(selectDestino.value);
    if (isNaN(destinoIdx)) return true;

    const destino = window.calles[destinoIdx];
    const numCarriles = destino.carriles;

    const carrilesUsados = new Set();
    let hayDuplicados = false;

    for (let i = 0; i < numCarriles; i++) {
        const selectCarril = document.getElementById(`carrilDestinoSalida${i}`);
        const probInput = document.getElementById(`probSalida${i}`);

        if (!selectCarril || !probInput) continue;

        const probabilidad = parseFloat(probInput.value);

        // Solo validar si la probabilidad es > 0 (salida activa)
        if (probabilidad > 0) {
            const carrilDestino = parseInt(selectCarril.value);

            if (carrilesUsados.has(carrilDestino)) {
                // Duplicado encontrado
                selectCarril.classList.add('is-invalid');
                hayDuplicados = true;
            } else {
                selectCarril.classList.remove('is-invalid');
                carrilesUsados.add(carrilDestino);
            }
        } else {
            selectCarril.classList.remove('is-invalid');
        }
    }

    return !hayDuplicados;
}

// Función para validar un campo de probabilidad individual
function validarProbabilidadSalida(index) {
    const probInput = document.getElementById(`probSalida${index}`);
    if (!probInput) return true;

    const prob = parseFloat(probInput.value);

    if (isNaN(prob) || prob < 0 || prob > 100) {
        probInput.classList.add('is-invalid');
        return false;
    } else {
        probInput.classList.remove('is-invalid');
        return true;
    }
}

// Función para validar suma de probabilidades = 100%
function validarSumaProbabilidades() {
    const selectDestino = document.getElementById('selectCalleDestino');
    const destinoIdx = parseInt(selectDestino.value);
    if (isNaN(destinoIdx)) return true;

    const destino = window.calles[destinoIdx];
    const numCarriles = destino.carriles;

    let suma = 0;
    for (let i = 0; i < numCarriles; i++) {
        const probInput = document.getElementById(`probSalida${i}`);
        if (probInput) {
            const prob = parseFloat(probInput.value) || 0;
            suma += prob;
        }
    }

    // Mostrar advertencia si la suma no es 100%
    const contenedor = document.getElementById('contenedorDistribucionesProbabilisticas');
    if (!contenedor) return true; // Si no existe el contenedor, salir

    let alertaSuma = contenedor.querySelector('.alerta-suma-probabilidades');

    if (Math.abs(suma - 100) > 0.01) {
        if (!alertaSuma) {
            alertaSuma = document.createElement('div');
            alertaSuma.className = 'alert alert-warning alert-sm mt-2 alerta-suma-probabilidades';
            alertaSuma.textContent = tr('streetConnection.legacy.sumWarning', { sum: suma.toFixed(1) });
            contenedor.insertBefore(alertaSuma, contenedor.firstChild);
        } else {
            alertaSuma.textContent = tr('streetConnection.legacy.sumWarning', { sum: suma.toFixed(1) });
        }
        return false;
    } else {
        if (alertaSuma) {
            alertaSuma.remove();
        }
        return true;
    }
}

// Función para validar posiciones
function validarPosiciones(index) {
    const selectOrigen = document.getElementById('selectCalleOrigen');
    const selectDestino = document.getElementById('selectCalleDestino');
    const origenIdx = parseInt(selectOrigen.value);
    const destinoIdx = parseInt(selectDestino.value);

    if (isNaN(origenIdx) || isNaN(destinoIdx)) return true;

    const origen = window.calles[origenIdx];
    const destino = window.calles[destinoIdx];

    const posOrigenInput = document.getElementById(`posOrigenSalida${index}`);
    const posDestinoInput = document.getElementById(`posDestinoSalida${index}`);

    if (!posOrigenInput || !posDestinoInput) return true;

    let isValid = true;

    // Validar posición origen
    const posOrigen = parseInt(posOrigenInput.value);
    if (isNaN(posOrigen) || posOrigen < 1 || posOrigen > origen.tamano) {
        posOrigenInput.classList.add('is-invalid');
        isValid = false;
    } else {
        posOrigenInput.classList.remove('is-invalid');
    }

    // Validar posición destino
    const posDestino = parseInt(posDestinoInput.value);
    if (isNaN(posDestino) || posDestino < 1 || posDestino > destino.tamano) {
        posDestinoInput.classList.add('is-invalid');
        isValid = false;
    } else {
        posDestinoInput.classList.remove('is-invalid');
    }

    return isValid;
}

// Función para validar carril origen
function validarCarrilOrigen() {
    const selectCarrilOrigenProb = document.getElementById('selectCarrilOrigenProb');
    if (!selectCarrilOrigenProb) return true;

    const selectOrigen = document.getElementById('selectCalleOrigen');
    const origenIdx = parseInt(selectOrigen.value);
    if (isNaN(origenIdx)) return true;

    const origen = window.calles[origenIdx];
    const carrilOrigen = parseInt(selectCarrilOrigenProb.value);

    // Validar que sea un carril válido (0-based)
    if (isNaN(carrilOrigen) || carrilOrigen < 0 || carrilOrigen >= origen.carriles) {
        selectCarrilOrigenProb.classList.add('is-invalid');
        return false;
    } else {
        selectCarrilOrigenProb.classList.remove('is-invalid');
        return true;
    }
}

function salidaCarril(calle, carril) {
    return window.getLaneExitCell?.(calle, carril) ?? calle.tamano - 1;
}

function entradaCarril(calle, carril) {
    return window.getLaneEntryCell?.(calle, carril) ?? 0;
}

const TIPOS_CONEXION_UI = {
    lineal: { labelKey: 'streetConnection.types.lineal', icon: '🟢' },
    incorporacion: { labelKey: 'streetConnection.types.incorporacion', icon: '🟠' },
    probabilistica: { labelKey: 'streetConnection.types.probabilistica', icon: '🟣' },
};

function tipoConexionUI(tipo) {
    return TIPOS_CONEXION_UI[String(tipo || '').toLocaleLowerCase()] || TIPOS_CONEXION_UI.lineal;
}

function etiquetaTipoConexion(tipo) {
    return tr(tipoConexionUI(tipo).labelKey);
}

function opcionCarril(carril) {
    const option = document.createElement('option');
    option.value = String(carril);
    option.textContent = tr('streetConnection.legacy.laneOption', { lane: carril + 1 });
    return option;
}

function campoConexion(labelText, control, helpText) {
    const column = document.createElement('div');
    column.className = 'col-md-6';
    const label = document.createElement('label');
    label.className = 'form-label small';
    label.textContent = labelText;
    const help = document.createElement('small');
    help.className = 'text-muted';
    help.textContent = helpText;
    column.append(label, control, help);
    return column;
}

function conexionesConSentidoValido(conexiones) {
    if (conexiones.some(conexion => window.isConnectionDirectionCompatible?.(conexion) === false)) {
        fluviNotify.error('streetConnection.errors.invalidDirection');
        return false;
    }
    return true;
}

function mostrarDialogoNuevaConexion() {
    if (!window.calles || window.calles.length < 2) {
        fluviNotify.error('streetConnection.errors.notEnoughStreets');
        return;
    }

    // LIMPIAR FORMULARIO - Remover clases de validación de intentos anteriores
    const selectCarrilDestinoIncorp = document.getElementById('selectCarrilDestinoIncorp');
    const inputPosInicial = document.getElementById('inputPosInicial');
    const selectCarrilOrigenProb = document.getElementById('selectCarrilOrigenProb');

    if (selectCarrilDestinoIncorp) selectCarrilDestinoIncorp.classList.remove('is-invalid');
    if (inputPosInicial) inputPosInicial.classList.remove('is-invalid');
    if (selectCarrilOrigenProb) selectCarrilOrigenProb.classList.remove('is-invalid');

    // Limpiar campos de probabilística si existen
    const probInputs = document.querySelectorAll('#camposProbabilistica input, #camposProbabilistica select');
    probInputs.forEach(input => input.classList.remove('is-invalid'));

    // Poblar selectores de calles
    const selectOrigen = document.getElementById('selectCalleOrigen');
    const selectDestino = document.getElementById('selectCalleDestino');

    selectOrigen.replaceChildren(new Option(tr('streetConnection.legacy.selectStreetSource'), ''));
    selectDestino.replaceChildren(new Option(tr('streetConnection.legacy.selectStreetDestination'), ''));

    // Mantener los índices originales al ordenar por nombre.
    const callesConIndices = window.streetListUI.sortedEntries(window.calles).map(({ street: calle, index }) => ({ calle, index }));

    // Poblar selectores con calles ordenadas
    callesConIndices.forEach(item => {
        const optionOrigen = document.createElement('option');
        optionOrigen.value = item.index;
        optionOrigen.textContent = `${item.index}: ${item.calle.nombre}`;
        selectOrigen.appendChild(optionOrigen);

        const optionDestino = document.createElement('option');
        optionDestino.value = item.index;
        optionDestino.textContent = `${item.index}: ${item.calle.nombre}`;
        selectDestino.appendChild(optionDestino);
    });

    // Mostrar el modal
    const modalElement = document.getElementById('modalNuevaConexion');
    const modal = new bootstrap.Modal(modalElement);

    // Agregar listener para limpiar el foco cuando se cierre el modal
    modalElement.addEventListener('hidden.bs.modal', function handleModalHidden() {
        // Remover el foco de cualquier elemento dentro del modal
        if (document.activeElement && modalElement.contains(document.activeElement)) {
            document.activeElement.blur();
        }
        // Remover este listener para evitar acumulación
        modalElement.removeEventListener('hidden.bs.modal', handleModalHidden);
    });

    modal.show();

    // Configurar cambio de tipo de conexión para mostrar/ocultar campos
    const selectTipoConexion = document.getElementById('selectTipoConexion');
    const camposIncorporacion = document.getElementById('camposIncorporacion');
    const camposProbabilistica = document.getElementById('camposProbabilistica');

    selectTipoConexion.addEventListener('change', function() {
        const tipo = this.value;
        camposIncorporacion.style.display = tipo === 'INCORPORACION' ? 'block' : 'none';
        camposProbabilistica.style.display = tipo === 'PROBABILISTICA' ? 'block' : 'none';

        // Poblar selectores según el tipo
        if (tipo === 'INCORPORACION') {
            poblarSelectorCarrilDestinoIncorp();
        } else if (tipo === 'PROBABILISTICA') {
            poblarSelectorCarrilOrigen();
            generarFormulariosDistribucion();
        }
    });

    // Detectar cambio en calle destino para regenerar formularios/selectores
    selectDestino.addEventListener('change', () => {
        const tipo = selectTipoConexion.value;
        if (tipo === 'PROBABILISTICA') {
            generarFormulariosDistribucion();
        } else if (tipo === 'INCORPORACION') {
            poblarSelectorCarrilDestinoIncorp();
        }
    });

    // Detectar cambio en calle origen para poblar selector de carril origen
    selectOrigen.addEventListener('change', () => {
        if (selectTipoConexion.value === 'PROBABILISTICA') {
            poblarSelectorCarrilOrigen();
            generarFormulariosDistribucion();
        }
    });

    // Función para poblar selector de carril origen (PROBABILISTICA)
    function poblarSelectorCarrilOrigen() {
        const selectCarrilOrigenProb = document.getElementById('selectCarrilOrigenProb');
        if (!selectCarrilOrigenProb) return;

        const origenIdx = parseInt(selectOrigen.value);

        if (isNaN(origenIdx) || origenIdx < 0 || origenIdx >= window.calles.length) {
            selectCarrilOrigenProb.replaceChildren(new Option(tr('streetConnection.legacy.sourceLaneFirst'), ''));
            return;
        }

        const origen = window.calles[origenIdx];
        const numCarriles = origen.carriles;

        selectCarrilOrigenProb.replaceChildren(
            ...Array.from({ length: numCarriles }, (_, carril) => opcionCarril(carril)),
        );
        // Seleccionar primer carril por defecto
        selectCarrilOrigenProb.value = '0';
        selectCarrilOrigenProb.onchange = () => { validarCarrilOrigen(); generarFormulariosDistribucion(); };
    }

    // Función para poblar selector de carril destino (INCORPORACION)
    function poblarSelectorCarrilDestinoIncorp() {
        const selectCarrilDestinoIncorp = document.getElementById('selectCarrilDestinoIncorp');
        const inputPosInicial = document.getElementById('inputPosInicial');

        if (!selectCarrilDestinoIncorp) return;

        const destinoIdx = parseInt(selectDestino.value);

        if (isNaN(destinoIdx) || destinoIdx < 0 || destinoIdx >= window.calles.length) {
            selectCarrilDestinoIncorp.replaceChildren(new Option(tr('streetConnection.legacy.destinationLaneFirst'), ''));
            if (inputPosInicial) {
                inputPosInicial.removeAttribute('max');
            }
            return;
        }

        const destino = window.calles[destinoIdx];
        const numCarriles = destino.carriles;

        selectCarrilDestinoIncorp.replaceChildren(
            ...Array.from({ length: numCarriles }, (_, carril) => opcionCarril(carril)),
        );
        // Seleccionar primer carril por defecto
        selectCarrilDestinoIncorp.value = '0';
        const updateDefaultEntry = () => {
            if (inputPosInicial) inputPosInicial.value = entradaCarril(destino, Number(selectCarrilDestinoIncorp.value)) + 1;
        };
        selectCarrilDestinoIncorp.onchange = updateDefaultEntry;
        updateDefaultEntry();

        // Actualizar límite máximo de posición inicial
        if (inputPosInicial) {
            inputPosInicial.setAttribute('max', destino.tamano);
            inputPosInicial.setAttribute('placeholder', `1-${destino.tamano}`);

            // Actualizar texto de ayuda
            const helpText = inputPosInicial.nextElementSibling;
            if (helpText && helpText.classList.contains('text-muted')) {
                helpText.textContent = tr('streetConnection.legacy.initialPositionHelpWithMax', { max: destino.tamano });
            }
        }
    }

    // Validar carril origen cuando cambie (ya declarado arriba en la limpieza)
    if (selectCarrilOrigenProb) {
        selectCarrilOrigenProb.addEventListener('change', validarCarrilOrigen);
    }

    // Función para generar formularios de distribución automáticamente
    function generarFormulariosDistribucion() {
        const contenedor = document.getElementById('contenedorDistribucionesProbabilisticas');
        const destinoIdx = parseInt(selectDestino.value);
        const origenIdx = parseInt(selectOrigen.value);
        const aviso = (key) => {
            const paragraph = document.createElement('p');
            paragraph.className = 'text-muted text-center py-3';
            paragraph.textContent = tr(key);
            contenedor.replaceChildren(paragraph);
        };

        if (isNaN(destinoIdx) || destinoIdx < 0 || destinoIdx >= window.calles.length) {
            aviso('streetConnection.legacy.noDestination');
            return;
        }

        if (isNaN(origenIdx) || origenIdx < 0 || origenIdx >= window.calles.length) {
            aviso('streetConnection.legacy.noSource');
            return;
        }

        const origen = window.calles[origenIdx];
        const destino = window.calles[destinoIdx];
        const numCarriles = destino.carriles;

        const wrapper = document.createElement('div');
        wrapper.className = 'mb-3';
        const heading = document.createElement('label');
        heading.className = 'form-label fw-bold';
        heading.append(tr('streetConnection.legacy.outputsTitle'), ' ');
        const badge = document.createElement('span');
        badge.className = 'badge bg-secondary';
        badge.textContent = tr('streetConnection.legacy.lanesAvailable', { count: numCarriles });
        heading.append(badge);
        const accordion = document.createElement('div');
        accordion.className = 'accordion';
        accordion.id = 'accordionDistribuciones';

        const opcionesCarriles = () => Array.from({ length: numCarriles }, (_, carril) => opcionCarril(carril));

        for (let i = 0; i < numCarriles; i++) {
            const collapseId = `collapseSalida${i}`;
            const isFirst = i === 0;

            // Distribuir probabilidades por defecto equitativamente
            const probPorDefecto = Math.floor(100 / numCarriles);
            const probExtra = 100 - (probPorDefecto * numCarriles); // Redondeo extra

            const item = document.createElement('div');
            item.className = 'accordion-item';
            const header = document.createElement('h2');
            header.className = 'accordion-header';
            const toggle = document.createElement('button');
            toggle.className = `accordion-button${isFirst ? '' : ' collapsed'}`;
            toggle.type = 'button';
            toggle.dataset.bsToggle = 'collapse';
            toggle.dataset.bsTarget = `#${collapseId}`;
            toggle.textContent = tr('streetConnection.legacy.exitTitle', { number: i + 1 });
            header.append(toggle);

            const collapse = document.createElement('div');
            collapse.id = collapseId;
            collapse.className = `accordion-collapse collapse${isFirst ? ' show' : ''}`;
            collapse.dataset.bsParent = '#accordionDistribuciones';
            const body = document.createElement('div');
            body.className = 'accordion-body';
            const row = document.createElement('div');
            row.className = 'row g-2';

            const selectCarril = document.createElement('select');
            selectCarril.className = 'form-select form-select-sm';
            selectCarril.id = `carrilDestinoSalida${i}`;
            selectCarril.append(...opcionesCarriles());

            const probInput = document.createElement('input');
            probInput.type = 'number';
            probInput.className = 'form-control form-control-sm';
            probInput.id = `probSalida${i}`;
            probInput.placeholder = '0-100';
            probInput.min = '0';
            probInput.max = '100';
            probInput.step = '1';
            probInput.value = String(probPorDefecto + (i === 0 ? probExtra : 0));

            const posOrigenInput = document.createElement('input');
            posOrigenInput.type = 'number';
            posOrigenInput.className = 'form-control form-control-sm';
            posOrigenInput.id = `posOrigenSalida${i}`;
            posOrigenInput.placeholder = `1-${origen.tamano}`;
            posOrigenInput.min = '1';
            posOrigenInput.max = String(origen.tamano);
            posOrigenInput.value = String(salidaCarril(origen, Number(selectCarrilOrigenProb.value)) + 1);

            const posDestinoInput = document.createElement('input');
            posDestinoInput.type = 'number';
            posDestinoInput.className = 'form-control form-control-sm';
            posDestinoInput.id = `posDestinoSalida${i}`;
            posDestinoInput.placeholder = `1-${destino.tamano}`;
            posDestinoInput.min = '1';
            posDestinoInput.max = String(destino.tamano);
            posDestinoInput.value = String(entradaCarril(destino, i) + 1);

            row.append(
                campoConexion(tr('streetConnection.legacy.destinationLane'), selectCarril, tr('streetConnection.legacy.destinationLaneHelp')),
                campoConexion(tr('streetConnection.legacy.probability'), probInput, tr('streetConnection.legacy.probabilityHelp')),
                campoConexion(tr('streetConnection.legacy.sourcePosition'), posOrigenInput, tr('streetConnection.legacy.sourcePositionHelp', { max: origen.tamano })),
                campoConexion(tr('streetConnection.legacy.destinationPosition'), posDestinoInput, tr('streetConnection.legacy.destinationPositionHelp', { max: destino.tamano })),
            );
            body.append(row);
            collapse.append(body);
            item.append(header, collapse);
            accordion.append(item);
        }

        const alertBox = document.createElement('div');
        alertBox.className = 'alert alert-warning small mt-2 mb-0';
        const important = document.createElement('strong');
        important.textContent = tr('streetConnection.legacy.importantTitle');
        const list = document.createElement('ul');
        list.className = 'mb-0 mt-1';
        for (const key of [
            'streetConnection.legacy.sumHelp',
            'streetConnection.legacy.uniqueLaneHelp',
            'streetConnection.legacy.oneBasedHelp',
        ]) {
            const item = document.createElement('li');
            item.textContent = tr(key);
            list.append(item);
        }
        alertBox.append(important, list);
        wrapper.append(heading, accordion, alertBox);
        contenedor.replaceChildren(wrapper);

        // Agregar listeners para validación en tiempo real
        for (let i = 0; i < numCarriles; i++) {
            const selectCarril = document.getElementById(`carrilDestinoSalida${i}`);
            const probInput = document.getElementById(`probSalida${i}`);
            const posOrigenInput = document.getElementById(`posOrigenSalida${i}`);
            const posDestinoInput = document.getElementById(`posDestinoSalida${i}`);

            if (selectCarril) {
                selectCarril.value = i; // Valor por defecto: cada salida va a su carril correspondiente
                selectCarril.addEventListener('change', () => {
                    validarCarrilesUnicos();
                    posDestinoInput.value = entradaCarril(destino, Number(selectCarril.value)) + 1;
                });
            }

            if (probInput) {
                probInput.addEventListener('input', () => {
                    validarProbabilidadSalida(i);
                    validarSumaProbabilidades();
                });
            }

            if (posOrigenInput) {
                posOrigenInput.addEventListener('input', () => {
                    validarPosiciones(i);
                });
            }

            if (posDestinoInput) {
                posDestinoInput.addEventListener('input', () => {
                    validarPosiciones(i);
                });
            }
        }
    }

    // Configurar evento del botón confirmar
    const btnConfirmar = document.getElementById('btnConfirmarNuevaConexion');

    // Remover handler anterior si existe (para evitar duplicados)
    if (handlerNuevaConexion !== null) {
        btnConfirmar.removeEventListener('click', handlerNuevaConexion);
    }

    // Crear nuevo handler
    handlerNuevaConexion = () => {
        const origenIdx = parseInt(selectOrigen.value);
        const destinoIdx = parseInt(selectDestino.value);
        const tipo = selectTipoConexion.value;

        // Validaciones básicas
        if (isNaN(origenIdx) || origenIdx < 0 || origenIdx >= window.calles.length) {
            fluviNotify.error('streetConnection.errors.sourceStreet');
            return;
        }

        if (isNaN(destinoIdx) || destinoIdx < 0 || destinoIdx >= window.calles.length) {
            fluviNotify.error('streetConnection.errors.destinationStreet');
            return;
        }

        if (origenIdx === destinoIdx) {
            fluviNotify.error('streetConnection.errors.sameStreet');
            return;
        }

        const origen = window.calles[origenIdx];
        const destino = window.calles[destinoIdx];
        let conexionesCreadas = [];

        if (tipo === "LINEAL") {
            // VALIDACIÓN DE DUPLICADOS: Verificar si ya existe una conexión lineal
            // Las conexiones lineales conectan cada carril i de origen al carril i de destino
            // Verificamos si ya existe la conexión del primer carril
            if (validarConexionDuplicada(origenIdx, 0, destinoIdx, 0)) {
                fluviNotify.error('streetConnection.errors.linealDuplicate', {
                    source: origen.nombre,
                    destination: destino.nombre,
                });
                return;
            }

            conexionesCreadas = crearConexionLinealSimple(origen, destino);
        } else if (tipo === "INCORPORACION") {
            const selectCarrilDestinoIncorp = document.getElementById('selectCarrilDestinoIncorp');
            const inputPosInicial = document.getElementById('inputPosInicial');

            const carrilDestino = parseInt(selectCarrilDestinoIncorp.value);
            const posInicialHumana = parseInt(inputPosInicial.value);

            if (isNaN(carrilDestino)) {
                fluviNotify.error('streetConnection.errors.selectDestinationLane');
                selectCarrilDestinoIncorp.classList.add('is-invalid');
                return;
            }

            if (isNaN(posInicialHumana)) {
                fluviNotify.error('streetConnection.errors.initialPosition');
                inputPosInicial.classList.add('is-invalid');
                return;
            }

            // Validar rango de carril destino (0-based)
            if (carrilDestino < 0 || carrilDestino >= destino.carriles) {
                fluviNotify.error('streetConnection.errors.destinationLaneRange', {
                    max: destino.carriles - 1,
                });
                selectCarrilDestinoIncorp.classList.add('is-invalid');
                return;
            }

            // Validar rango de posición inicial (1-based para el usuario)
            if (posInicialHumana < 1 || posInicialHumana > destino.tamano) {
                fluviNotify.error('streetConnection.errors.initialPositionRange', {
                    max: destino.tamano,
                });
                inputPosInicial.classList.add('is-invalid');
                return;
            }

            // Convertir de índice humano a índice de computadora
            const posInicial = (posInicialHumana - 1 - entradaCarril(destino, carrilDestino)) *
                (window.getLaneDirection?.(destino, carrilDestino) ?? 1);

            // VALIDACIÓN DE DUPLICADOS: Verificar si ya existe una conexión de incorporación
            // Las conexiones de incorporación conectan TODOS los carriles de origen al carrilDestino
            // Así que verificamos si ya existe alguna conexión del primer carril de origen al carril destino
            if (validarConexionDuplicada(origenIdx, 0, destinoIdx, carrilDestino)) {
                fluviNotify.error('streetConnection.errors.incorporationDuplicate', {
                    source: origen.nombre,
                    lane: carrilDestino + 1,
                    destination: destino.nombre,
                });
                selectCarrilDestinoIncorp.classList.add('is-invalid');
                return;
            }

            conexionesCreadas = crearConexionIncorporacionSimple(origen, destino, carrilDestino, posInicial);
        } else if (tipo === "PROBABILISTICA") {
            const carrilOrigen = parseInt(document.getElementById('selectCarrilOrigenProb').value);

            if (isNaN(carrilOrigen)) {
                fluviNotify.error('streetConnection.errors.selectSourceLane');
                return;
            }

            // Validar que esté en el rango correcto (0-based)
            if (carrilOrigen < 0 || carrilOrigen >= origen.carriles) {
                fluviNotify.error('streetConnection.errors.sourceLaneRange', {
                    max: origen.carriles - 1,
                });
                return;
            }

            // Validar que no haya carriles duplicados
            if (!validarCarrilesUnicos()) {
                fluviNotify.error('streetConnection.errors.duplicateDestinationLanes');
                return;
            }

            // Recopilar distribuciones desde el formulario
            const distribuciones = [];
            for (let i = 0; i < destino.carriles; i++) {
                const carrilDestinoSelect = document.getElementById(`carrilDestinoSalida${i}`);
                const probabilidadInput = document.getElementById(`probSalida${i}`);
                const posOrigenInput = document.getElementById(`posOrigenSalida${i}`);
                const posDestinoInput = document.getElementById(`posDestinoSalida${i}`);

                if (!carrilDestinoSelect || !probabilidadInput || !posOrigenInput || !posDestinoInput) {
                    continue; // Saltar si faltan campos
                }

                const carrilDestino = parseInt(carrilDestinoSelect.value); // Ya viene como índice 0-based
                const probabilidad = parseFloat(probabilidadInput.value) / 100; // Convertir % a decimal
                const posOrigenHumano = parseInt(posOrigenInput.value);
                const posDestinoHumano = parseInt(posDestinoInput.value);

                // Validar valores
                if (isNaN(carrilDestino) || isNaN(probabilidad) || isNaN(posOrigenHumano) || isNaN(posDestinoHumano)) {
                    fluviNotify.error('streetConnection.errors.exitInvalidValues', {
                        exit: i + 1,
                    });
                    posOrigenInput.classList.add('is-invalid');
                    posDestinoInput.classList.add('is-invalid');
                    return;
                }

                if (probabilidad < 0 || probabilidad > 1) {
                    fluviNotify.error('streetConnection.errors.exitProbabilityRange', {
                        exit: i + 1,
                    });
                    probabilidadInput.classList.add('is-invalid');
                    return;
                }

                // VALIDACIÓN ESTRICTA: Posición origen debe estar entre 1 y tamaño de calle origen
                if (posOrigenHumano < 1 || posOrigenHumano > origen.tamano) {
                    fluviNotify.error('streetConnection.errors.exitSourceRange', {
                        exit: i + 1,
                        max: origen.tamano,
                    });
                    posOrigenInput.classList.add('is-invalid');
                    return;
                }

                // VALIDACIÓN ESTRICTA: Posición destino debe estar entre 1 y tamaño de calle destino
                if (posDestinoHumano < 1 || posDestinoHumano > destino.tamano) {
                    fluviNotify.error('streetConnection.errors.exitDestinationRange', {
                        exit: i + 1,
                        max: destino.tamano,
                    });
                    posDestinoInput.classList.add('is-invalid');
                    return;
                }

                // Solo agregar si tiene probabilidad > 0
                if (probabilidad > 0) {
                    // VALIDACIÓN DE DUPLICADOS: Verificar si ya existe esta conexión
                    if (validarConexionDuplicada(origenIdx, carrilOrigen, destinoIdx, carrilDestino)) {
                        fluviNotify.error('streetConnection.errors.exitDuplicate', {
                            sourceLane: carrilOrigen + 1,
                            source: origen.nombre,
                            destinationLane: carrilDestino + 1,
                            destination: destino.nombre,
                        });
                        carrilDestinoSelect.classList.add('is-invalid');
                        return;
                    }

                    // Convertir de índice humano (1,2,3...) a índice computadora (0,1,2...)
                    const posOrigen = posOrigenHumano - 1;
                    const posDestino = posDestinoHumano - 1;

                    distribuciones.push({
                        carrilDestino: carrilDestino,
                        posOrigen: posOrigen,
                        posDestino: posDestino,
                        probabilidad: probabilidad
                    });
                }
            }

            if (distribuciones.length === 0) {
                fluviNotify.error('streetConnection.errors.noExit');
                return;
            }

            // Crear conexión con múltiples distribuciones
            conexionesCreadas = crearConexionProbabilisticaAvanzada(origen, carrilOrigen, destino, distribuciones);
        }

        if (conexionesCreadas && conexionesCreadas.length > 0) {
            // Guardar en simulación actual con todos los detalles necesarios
            simulacionActual.conexiones.push({
                origenIdx,
                destinoIdx,
                tipo,
                detalles: conexionesCreadas.map(c => ({
                    carrilOrigen: c.carrilOrigen,
                    carrilDestino: c.carrilDestino,
                    posOrigen: c.posOrigen,
                    posDestino: c.posDestino,
                    probabilidad: c.probabilidadTransferencia
                }))
            });

            // IMPORTANTE: Reinicializar intersecciones para que la simulación reconozca las nuevas conexiones
            if (window.inicializarIntersecciones) {
                window.inicializarIntersecciones();
                console.log('🔄 Intersecciones reinicializadas');
            }

            if (window.construirMapaIntersecciones) {
                window.construirMapaIntersecciones();
                console.log('🗺️ Mapa de intersecciones reconstruido');
            }

            // Renderizar canvas
            if (window.renderizarCanvas) {
                window.renderizarCanvas();
            }

            // Renderizar en PixiJS si está activo
            if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
                // Limpiar y re-renderizar todas las conexiones
                window.pixiApp.sceneManager.conexionRenderer?.clearAll();
                if (window.conexiones && window.mostrarConexiones) {
                    window.pixiApp.sceneManager.conexionRenderer?.renderAll(window.conexiones);
                }
            }

            console.log(`✅ Conexión ${tipo} creada entre "${origen.nombre}" y "${destino.nombre}"`);
            console.log('📊 Detalles de conexión:', conexionesCreadas);

            // Actualizar lista de conexiones si está visible
            const listaContainer = document.getElementById('listaConexionesContainer');
            if (listaContainer && listaContainer.style.display !== 'none') {
                actualizarListaConexiones(window.calleSeleccionada);
            }

            fluviNotify.success('notifications.streetConnection.created', {
                type: etiquetaTipoConexion(tipo),
            });

            // Cerrar modal correctamente
            // Remover el foco antes de cerrar para evitar errores de accesibilidad
            const modalElement = document.getElementById('modalNuevaConexion');
            if (modalElement && document.activeElement) {
                // Mover el foco fuera del modal antes de cerrarlo
                document.activeElement.blur();
            }
            modal.hide();

            // Resetear formulario
            selectOrigen.value = '';
            selectDestino.value = '';
            selectTipoConexion.value = 'LINEAL';
            camposIncorporacion.style.display = 'none';
            camposProbabilistica.style.display = 'none';

            // Limpiar contenedor de distribuciones
            const contenedor = document.getElementById('contenedorDistribucionesProbabilisticas');
            if (contenedor) {
                const paragraph = document.createElement('p');
                paragraph.className = 'text-muted text-center py-3';
                paragraph.textContent = tr('streetConnection.legacy.noDestination');
                contenedor.replaceChildren(paragraph);
            }

            // Nota: No removemos el listener aquí porque lo reutilizamos
            // Se removerá automáticamente la próxima vez que se abra el modal
        }
    };

    // Agregar el nuevo handler
    btnConfirmar.addEventListener('click', handlerNuevaConexion);
}

// ==================== FUNCIONES AUXILIARES DE CONEXIÓN ====================

function crearConexionLinealSimple(origen, destino, noPush = false) {
    if (typeof window.crearConexionLineal === 'function') {
        const conexiones = window.crearConexionLineal(origen, destino);
        if (!conexionesConSentidoValido(conexiones)) return [];

        if (typeof window.registrarConexiones === 'function') {
            window.registrarConexiones(conexiones);
        }

        // Solo agregar a window.conexiones si no se especifica noPush
        if (!noPush && window.conexiones) {
            window.conexiones.push(...conexiones);
        }

        return conexiones;
    }
    return [];
}

function crearConexionIncorporacionSimple(origen, destino, carrilDestino, posInicial, modoCruzado = 0, noPush = false) {
    if (typeof window.crearConexionIncorporacion === 'function') {
        const conexiones = window.crearConexionIncorporacion(origen, destino, carrilDestino, posInicial, modoCruzado);
        if (!conexionesConSentidoValido(conexiones)) return [];

        if (typeof window.registrarConexiones === 'function') {
            window.registrarConexiones(conexiones);
        }

        // Solo agregar a window.conexiones si no se especifica noPush
        if (!noPush && window.conexiones) {
            window.conexiones.push(...conexiones);
        }

        return conexiones;
    }
    return [];
}

function crearConexionProbabilisticaSimple(origen, carrilOrigen, destino, carrilDestino, probabilidad, noPush = false) {
    if (typeof window.crearConexionProbabilistica === 'function') {
        const distribucion = [{
            carrilDestino: carrilDestino,
            posOrigen: salidaCarril(origen, carrilOrigen),
            posDestino: entradaCarril(destino, carrilDestino),
            probabilidad: probabilidad
        }];

        const conexiones = window.crearConexionProbabilistica(origen, carrilOrigen, destino, distribucion);

        if (typeof window.registrarConexiones === 'function') {
            window.registrarConexiones(conexiones);
        }

        // Solo agregar a window.conexiones si no se especifica noPush
        if (!noPush && window.conexiones) {
            window.conexiones.push(...conexiones);
        }

        return conexiones;
    }
    return [];
}

// Crear conexión probabilística avanzada con múltiples distribuciones
function crearConexionProbabilisticaAvanzada(origen, carrilOrigen, destino, distribuciones, noPush = false) {
    if (typeof window.crearConexionProbabilistica === 'function') {
        // La distribución ya viene en el formato correcto: [{carrilDestino, posOrigen, posDestino, probabilidad}, ...]
        const conexiones = window.crearConexionProbabilistica(origen, carrilOrigen, destino, distribuciones);
        if (!conexionesConSentidoValido(conexiones)) return [];

        if (typeof window.registrarConexiones === 'function') {
            window.registrarConexiones(conexiones);
        }

        // Solo agregar a window.conexiones si no se especifica noPush
        if (!noPush && window.conexiones) {
            window.conexiones.push(...conexiones);
        }

        console.log(`🎲 Conexión probabilística avanzada creada: ${origen.nombre}[C${carrilOrigen}] → ${destino.nombre}`);
        console.log(`   → ${distribuciones.length} salida(s) configurada(s)`);

        return conexiones;
    }
    return [];
}

// ==================== DIÁLOGO NUEVO EDIFICIO ====================

function mostrarDialogoNuevoEdificio() {
    console.log('🏢 mostrarDialogoNuevoEdificio() llamada');

    try {
        // Limpiar formulario
        const inputNombre = document.getElementById('inputNombreEdificio');
        const checkEst = document.getElementById('checkEstacionamiento');
        const listaConex = document.getElementById('listaConexionesEdificio');

        if (inputNombre) inputNombre.value = '';
        if (checkEst) checkEst.checked = false;
        if (window.toggleEstacionamientoConfig) toggleEstacionamientoConfig(false);
        if (listaConex) listaConex.innerHTML = '';
        window.contadorPares = 0;

        // Restaurar título y botón para modo crear
        const modalElement = document.getElementById('modalNuevoEdificio');
        if (!modalElement) {
            console.error('❌ No se encontró el modal modalNuevoEdificio');
            return;
        }

        const modalTitle = modalElement.querySelector('#modalNuevoEdificioLabel');
        const btnConfirmar = document.getElementById('btnConfirmarNuevoEdificio');

        // Un diálogo cancelado conserva su listener: quitarlo antes de abrir otro.
        if (handlerNuevoEdificio) {
            btnConfirmar.removeEventListener('click', handlerNuevoEdificio);
        }

        if (modalTitle) modalTitle.textContent = tr('buildingEditor.titleNew');
        if (btnConfirmar) btnConfirmar.textContent = tr('buildingEditor.create');

        // Cambiar color del header a verde para modo agregar
        const modalHeader = modalElement.querySelector('.modal-header');
        if (modalHeader) {
            modalHeader.classList.remove('bg-primary', 'bg-warning', 'text-dark');
            modalHeader.classList.add('bg-success', 'text-white');
        }

        // Mostrar el modal
        const modal = new bootstrap.Modal(modalElement);
        modal.show();
        console.log('✅ Modal mostrado');

        // Configurar evento del botón confirmar
        handlerNuevoEdificio = () => {
            const label = document.getElementById('inputNombreEdificio').value;
            const x = parseFloat(document.getElementById('inputXEdificio').value);
            const y = parseFloat(document.getElementById('inputYEdificio').value);
            const width = parseFloat(document.getElementById('inputWidthEdificio').value);
            const height = parseFloat(document.getElementById('inputHeightEdificio').value);
            const angle = parseFloat(document.getElementById('inputAnguloEdificio').value);

            // Validaciones básicas
            if (!label || label.trim() === '') {
                fluviNotify.error('notifications.buildingEditor.nameRequired');
                return;
            }

            if (isNaN(x) || isNaN(y) || isNaN(width) || isNaN(height) || isNaN(angle)) {
                fluviNotify.error('notifications.buildingEditor.invalidNumbers');
                return;
            }

            if (width <= 0 || height <= 0) {
                fluviNotify.error('notifications.buildingEditor.sizePositive');
                return;
            }

            // Agregar edificio
            const edificio = agregarEdificio(label, x, y, width, height, angle);

            // Configurar como estacionamiento si está marcado
            const esEstacionamiento = document.getElementById('checkEstacionamiento').checked;
            if (esEstacionamiento) {
                const capacidad = Number(document.getElementById('inputCapacidad').value);
                const conexiones = window.recolectarConexiones();
                const { probEntrada, probSalida } = window.recolectarProbabilidades();

                if (conexiones.length === 0) {
                    fluviNotify.warning('notifications.parking.noConnections');
                } else {
                    // Configurar estacionamiento
                    const exito = window.configurarEstacionamiento(edificio, conexiones, capacidad);
                    if (exito) {
                        edificio.probabilidadesEntrada = probEntrada;
                        edificio.probabilidadesSalida = probSalida;
                        console.log('✅ Edificio configurado como estacionamiento');
                    } else {
                        const reason = window.validarConfiguracionEstacionamiento(edificio, conexiones, capacidad) || tr('parking.validation.applyFailed');
                        fluviNotify.error('notifications.parking.invalidConfiguration', { reason });
                    }
                }
            }

            // Cerrar modal
            modal.hide();

            // Remover listener
            btnConfirmar.removeEventListener('click', handlerNuevoEdificio);
            handlerNuevoEdificio = null;
        };

        btnConfirmar.addEventListener('click', handlerNuevoEdificio);

    } catch (error) {
        console.error('❌ Error en mostrarDialogoNuevoEdificio:', error);
    }
}

// ==================== UTILIDADES ====================

/**
 * Muestra un toast de Bootstrap
 * @param {string} mensaje - Mensaje a mostrar
 * @param {string} tipo - 'success', 'danger', 'warning', 'info'
 */
function mostrarToast(mensaje, tipo = 'success') {
    const container = document.querySelector('.toast-container');
    if (!container) {
        console.warn('⚠️ Contenedor de toasts no encontrado, usando alert');
        alert(mensaje);
        return;
    }

    // Mapeo de tipos a iconos y colores
    const config = {
        success: { icon: '✅', bg: 'bg-success', textClass: 'text-white' },
        danger: { icon: '❌', bg: 'bg-danger', textClass: 'text-white' },
        warning: { icon: '⚠️', bg: 'bg-warning', textClass: 'text-dark' },
        info: { icon: 'ℹ️', bg: 'bg-info', textClass: 'text-white' }
    };

    const { icon, bg, textClass} = config[tipo] || config.success;

    // Crear el toast
    const toastId = `toast-${Date.now()}`;
    const toastHTML = `
        <div id="${toastId}" class="toast ${bg} ${textClass}" role="alert" aria-live="assertive" aria-atomic="true">
            <div class="toast-header ${bg} ${textClass}">
                <strong class="me-auto">${icon} Notificación</strong>
                <button type="button" class="btn-close ${textClass === 'text-white' ? 'btn-close-white' : ''}" data-bs-dismiss="toast" aria-label="Close"></button>
            </div>
            <div class="toast-body">
                ${mensaje}
            </div>
        </div>
    `;

    // Insertar el toast
    container.insertAdjacentHTML('beforeend', toastHTML);

    // Inicializar y mostrar el toast
    const toastElement = document.getElementById(toastId);
    const toast = new bootstrap.Toast(toastElement, {
        autohide: true,
        delay: 4000
    });
    toast.show();

    // Eliminar del DOM después de ocultarse
    toastElement.addEventListener('hidden.bs.toast', () => {
        toastElement.remove();
    });
}

// ==================== AGREGAR EDIFICIO ====================

function agregarEdificio(label, x, y, width, height, angle) {
    // Inicializar array de edificios si no existe
    if (!window.edificios) {
        window.edificios = [];
    }

    // Crear edificio
    const edificio = {
        id: `edificio_${Date.now()}_${Math.random().toString(36).substr(2, 9)}`,
        label: label,
        x: x,
        y: y,
        width: width,
        height: height,
        angle: angle || 0,
        color: '#8B4513', // Color café por defecto

        // Sistema de estacionamiento
        esEstacionamiento: false,
        capacidadMaxima: 50,
        vehiculosActuales: 0,
        conexiones: [], // Array de objetos {tipo: 'entrada'|'salida', calle, carril, indice, probabilidad}

        // Probabilidades por hora (24 horas)
        probabilidadesEntrada: Array(24).fill(0.3), // 30% por defecto
        probabilidadesSalida: Array(24).fill(0.2)   // 20% por defecto
    };

    // Agregar a la lista global
    window.edificios.push(edificio);

    // Agregar a simulación actual
    // After a JSON load, simulacionActual.edificios and window.edificios can be
    // the same array. Do not append the same gesture twice in that case.
    if (simulacionActual.edificios !== window.edificios) {
        simulacionActual.edificios.push(edificio);
    }

    // Actualizar selectores
    actualizarSelectorEdificios();

    // Renderizar en PixiJS si está activo
    if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
        window.pixiApp.sceneManager.edificioRenderer?.renderEdificio(edificio);
    }

    // Renderizar Canvas 2D si existe
    if (window.renderizarCanvas) {
        window.renderizarCanvas();
    }

    console.log(`✅ Edificio "${label}" agregado a la simulación`);
    return edificio;
}

window.agregarEdificio = agregarEdificio;

// ==================== EDITAR EDIFICIO ====================

/**
 * Actualiza el estado del botón "Editar Edificio" según la selección
 */
function actualizarBotonEditarEdificio() {
    const btnEditarEdificio = document.getElementById('btnEditarEdificio');
    if (!btnEditarEdificio) return;
    // Rectangular buildings use the always-live unified inspector instead.
    btnEditarEdificio.style.display = 'none';
}

/**
 * Abre el modal de edificio en modo edición
 */
function editarEdificioSeleccionado() {
    if (!window.edificioSeleccionado) {
        fluviNotify.warning('notifications.buildingEditor.noSelection');
        return;
    }

    const edificio = window.edificioSeleccionado;
    console.log('✏️ Editando edificio:', edificio.label);

    // Abrir modal
    const modal = document.getElementById('modalNuevoEdificio');
    if (!modal) {
        console.error('❌ Modal modalNuevoEdificio no encontrado');
        return;
    }

    // Cambiar título y botón para modo edición
    const modalTitle = modal.querySelector('#modalNuevoEdificioLabel');
    const btnConfirmar = document.getElementById('btnConfirmarNuevoEdificio');

    if (modalTitle) modalTitle.textContent = tr('buildingEditor.titleEdit');
    if (btnConfirmar) btnConfirmar.textContent = tr('buildingEditor.update');

    // Cambiar color del header a amarillo para modo edición
    const modalHeader = modal.querySelector('.modal-header');
    if (modalHeader) {
        modalHeader.classList.remove('bg-primary', 'bg-success');
        modalHeader.classList.add('bg-warning', 'text-dark');
    }

    const bsModal = new bootstrap.Modal(modal);

    // Poblar campos básicos
    document.getElementById('inputNombreEdificio').value = edificio.label || '';
    document.getElementById('inputXEdificio').value = edificio.x || 0;
    document.getElementById('inputYEdificio').value = edificio.y || 0;
    document.getElementById('inputWidthEdificio').value = edificio.width || 50;
    document.getElementById('inputHeightEdificio').value = edificio.height || 50;
    document.getElementById('inputAnguloEdificio').value = edificio.angle || 0;

    // Configurar estacionamiento si aplica
    const checkEstacionamiento = document.getElementById('checkEstacionamiento');
    checkEstacionamiento.checked = edificio.esEstacionamiento || false;
    window.toggleEstacionamientoConfig(checkEstacionamiento.checked);

    if (edificio.esEstacionamiento) {
        // Capacidad
        document.getElementById('inputCapacidad').value = edificio.capacidadMaxima || 50;

        // Poblar conexiones existentes
        window.contadorPares = 0;
        const listaConexiones = document.getElementById('listaConexionesEdificio');
        if (listaConexiones) {
            listaConexiones.innerHTML = ''; // Limpiar

            // Agrupar conexiones en pares (entrada + salida)
            const entradas = edificio.conexiones.filter(c => c.tipo === 'entrada');
            const salidas = edificio.conexiones.filter(c => c.tipo === 'salida');
            const maxPares = Math.max(entradas.length, salidas.length);

            for (let i = 0; i < maxPares; i++) {
                window.agregarParConexion();
                const parId = `par_${window.contadorPares}`;

                // Poblar entrada (convertir de 0-indexed a 1-indexed para mostrar)
                if (entradas[i]) {
                    const entrada = entradas[i];
                    document.getElementById(`${parId}_entrada_calle`).value = entrada.calleId || '';
                    document.getElementById(`${parId}_entrada_carril`).value = (entrada.carril + 1) || 1;
                    document.getElementById(`${parId}_entrada_indice`).value = (entrada.indice + 1) || 1;
                }

                // Poblar salida (convertir de 0-indexed a 1-indexed para mostrar)
                if (salidas[i]) {
                    const salida = salidas[i];
                    document.getElementById(`${parId}_salida_calle`).value = salida.calleId || '';
                    document.getElementById(`${parId}_salida_carril`).value = (salida.carril + 1) || 1;
                    document.getElementById(`${parId}_salida_indice`).value = (salida.indice + 1) || 1;
                }
            }
        }

        // Poblar probabilidades por hora
        if (edificio.probabilidadesEntrada && edificio.probabilidadesSalida) {
            for (let hora = 0; hora < 24; hora++) {
                const sliderEntrada = document.getElementById(`probEntrada_${hora}`);
                const badgeEntrada = document.getElementById(`valEntrada_${hora}`);
                const sliderSalida = document.getElementById(`probSalida_${hora}`);
                const badgeSalida = document.getElementById(`valSalida_${hora}`);

                if (sliderEntrada && badgeEntrada) {
                    // IMPORTANTE: Usar ?? en lugar de || para permitir valor 0
                    const valorEntrada = Math.round((edificio.probabilidadesEntrada[hora] ?? 0.3) * 100);
                    sliderEntrada.value = valorEntrada;
                    badgeEntrada.textContent = valorEntrada + '%';
                }

                if (sliderSalida && badgeSalida) {
                    // IMPORTANTE: Usar ?? en lugar de || para permitir valor 0
                    const valorSalida = Math.round((edificio.probabilidadesSalida[hora] ?? 0.2) * 100);
                    sliderSalida.value = valorSalida;
                    badgeSalida.textContent = valorSalida + '%';
                }
            }
        }
    }

    bsModal.show();

    // Cambiar el handler del botón de confirmación para modo edición
    const btnEditar = document.getElementById('btnConfirmarNuevoEdificio');
    if (btnEditar) {
        // Remover listeners previos
        const nuevoBtn = btnEditar.cloneNode(true);
        btnEditar.parentNode.replaceChild(nuevoBtn, btnEditar);

        // Agregar nuevo listener para modo edición
        nuevoBtn.addEventListener('click', () => {
            // Recolectar valores del formulario
            const enteredLabel = document.getElementById('inputNombreEdificio').value;
            const label = enteredLabel.trim() ? enteredLabel : (edificio.label || tr('buildingInspector.defaultName', { number: window.edificios.indexOf(edificio) + 1 }));
            if (label !== edificio.label) window.buildingImageAppearance?.preserveBundledIdentity(edificio);
            edificio.label = label;
            edificio.x = parseFloat(document.getElementById('inputXEdificio').value) || 0;
            edificio.y = parseFloat(document.getElementById('inputYEdificio').value) || 0;
            edificio.width = parseFloat(document.getElementById('inputWidthEdificio').value) || 50;
            edificio.height = parseFloat(document.getElementById('inputHeightEdificio').value) || 50;
            edificio.angle = parseFloat(document.getElementById('inputAnguloEdificio').value) || 0;

            // Actualizar configuración de estacionamiento
            const esEstacionamiento = document.getElementById('checkEstacionamiento').checked;
            if (esEstacionamiento) {
                const capacidad = Number(document.getElementById('inputCapacidad').value);
                const conexiones = window.recolectarConexiones();
                const { probEntrada, probSalida } = window.recolectarProbabilidades();

                const error = window.validarConfiguracionEstacionamiento(edificio, conexiones, capacidad);
                if (error) {
                    fluviNotify.error('notifications.parking.invalidConfiguration', { reason: error });
                    return;
                }
                window.configurarEstacionamiento(edificio, conexiones, capacidad);
                edificio.probabilidadesEntrada = probEntrada;
                edificio.probabilidadesSalida = probSalida;
            } else {
                // Desactivar estacionamiento
                if (window.limpiarConexionesEdificio) {
                    window.limpiarConexionesEdificio(edificio);
                }
                edificio.conexiones = [];
            }

            // Actualizar selectores
            actualizarSelectorEdificios();

            // Re-renderizar
            if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
                // Re-renderizar el edificio actualizado
                window.pixiApp.sceneManager.edificioRenderer?.renderAll(window.edificios);

                // Re-renderizar contadores si están visibles
                if (window.mostrarContadores) {
                    window.pixiApp.sceneManager.renderContadores();
                }
            }

            if (window.renderizarCanvas) {
                window.renderizarCanvas();
            }

            bsModal.hide();
            console.log(`✅ Edificio "${edificio.label}" actualizado`);
            fluviNotify.success('notifications.buildingEditor.updated', { name: edificio.label });
        });
    }
}

// Exponer funciones globalmente
window.actualizarBotonEditarEdificio = actualizarBotonEditarEdificio;
window.editarEdificioSeleccionado = editarEdificioSeleccionado;

// ==================== ACTUALIZAR SELECTORES ====================

function actualizarSelectorCalles() {
    window.uTurnControls?.refresh();
    const selectCalle = document.getElementById('selectCalle');
    const selectCalleEditor = document.getElementById('selectCalleEditor');

    // Actualizar selector en Configuración de Calles
    if (selectCalle && window.calles) {
        // Limpiar opciones existentes (excepto la primera)
        while (selectCalle.options.length > 1) {
            selectCalle.remove(1);
        }

        // Agregar todas las calles
        window.streetListUI.sortedEntries(window.calles).forEach(({ street: calle, index }) => {
            const option = document.createElement('option');
            option.value = index;
            option.textContent = calle.nombre;
            selectCalle.appendChild(option);
        });
    }

    // Actualizar selector en Constructor de Mapas
    if (selectCalleEditor && window.calles) {
        // Limpiar opciones existentes (excepto la primera)
        while (selectCalleEditor.options.length > 1) {
            selectCalleEditor.remove(1);
        }

        // Agregar todas las calles
        window.streetListUI.sortedEntries(window.calles).forEach(({ street: calle, index }) => {
            const option = document.createElement('option');
            option.value = index;
            option.textContent = calle.nombre;
            selectCalleEditor.appendChild(option);
        });
    }
}

function actualizarSelectorEdificios() {
    const selectEdificio = document.getElementById('selectEdificio');
    if (!selectEdificio || !window.edificios) return;

    // Limpiar opciones existentes (excepto la primera)
    while (selectEdificio.options.length > 1) {
        selectEdificio.remove(1);
    }

    // Crear array de edificios con sus índices originales
    const edificiosConIndice = window.edificios.map((edificio, index) => ({
        edificio: edificio,
        index: index,
        label: edificio.label || tr('buildingInspector.defaultName', { number: index + 1 })
    }));

    // Ordenar alfabéticamente por label
    edificiosConIndice.sort((a, b) => a.label.localeCompare(b.label, 'es', { sensitivity: 'base' }));

    // Agregar todos los edificios ordenados
    edificiosConIndice.forEach(item => {
        const option = document.createElement('option');
        option.value = item.index;
        option.textContent = item.label;
        selectEdificio.appendChild(option);
    });
}

window.actualizarSelectorEdificios = actualizarSelectorEdificios;

// ==================== ELIMINAR OBJETO SELECCIONADO ====================

function eliminarObjetoSeleccionado(options = {}) {
    const calle = window.calleSeleccionada;
    const edificio = window.edificioSeleccionado;
    // The Supr/Delete shortcut can remove a street in one keystroke; every
    // other entry point keeps the confirmation prompt.
    const confirmarCalle = options?.confirmar !== false;

    if (!calle && !edificio) {
        fluviNotify.warning('notifications.streetEditor.noSelection');
        return;
    }

    if (calle) {
        if (confirmarCalle && !confirm(tr('streetEditor.confirmDelete', { name: calle.nombre }))) return;

        const index = window.calles.indexOf(calle);
        if (index !== -1) {
            window.streetEditPause?.();
            if (window.editorCalles?.objetoEditando === calle) window.editorCalles.salirModoEdicion();
            const deletedStreet = window.calles[index];
            const refersToDeletedStreet = connection =>
                connection?.origen === deletedStreet || connection?.destino === deletedStreet;

            // Remove live links first, then rebuild the per-lane outgoing indexes
            // used by the traffic step. Filtering by object identity keeps streets
            // with duplicate or similar names untouched.
            if (Array.isArray(window.conexiones)) {
                const removedConnections = window.conexiones.filter(refersToDeletedStreet);
                const remainingConnections = window.conexiones.filter(connection => !refersToDeletedStreet(connection));
                window.conexiones.splice(0, window.conexiones.length, ...remainingConnections);
                (window.calles || []).forEach(street => {
                    (street.conexionesSalida || []).forEach((laneConnections, lane) => {
                        street.conexionesSalida[lane] = (laneConnections || [])
                            .filter(candidate => !refersToDeletedStreet(candidate));
                    });
                });
                removedConnections.forEach(connection => {
                    const origin = connection.origen;
                    if (origin === deletedStreet) return;
                    const position = connection.posOrigen === -1 ? origin.tamano - 1 : connection.posOrigen;
                    if (origin.celulasEsperando?.[connection.carrilOrigen]?.[position] !== undefined &&
                        !origin.conexionesSalida[connection.carrilOrigen].some(candidate =>
                            (candidate.posOrigen === -1 ? origin.tamano - 1 : candidate.posOrigen) === position)) {
                        origin.celulasEsperando[connection.carrilOrigen][position] = false;
                    }
                });
            }

            // Remove both endpoints of each parking pair that touches this street,
            // and clear the corresponding marks on every surviving street.
            (window.edificios || []).forEach(edificio => {
                const parkingConnections = edificio.conexiones || [];
                const pairIndexByConnection = new Map();
                const pairCounts = { entrada: 0, salida: 0 };
                parkingConnections.forEach(connection => {
                    const type = connection.tipo;
                    pairIndexByConnection.set(connection, pairCounts[type]);
                    pairCounts[type]++;
                });
                const deletedPairIndexes = new Set(parkingConnections
                    .filter(connection => connection.calleId === deletedStreet.id || connection.calleId === deletedStreet.nombre)
                    .map(connection => pairIndexByConnection.get(connection)));
                if (!deletedPairIndexes.size) return;

                const removedConnections = parkingConnections.filter(connection => deletedPairIndexes.has(pairIndexByConnection.get(connection)));
                edificio.conexiones = parkingConnections.filter(connection => !deletedPairIndexes.has(pairIndexByConnection.get(connection)));
                (window.calles || []).forEach(street => {
                    if (!street.conexionesEstacionamiento) return;
                    removedConnections.forEach(connection => {
                        if (connection.calleId !== (street.id ?? street.nombre)) return;
                        street.conexionesEstacionamiento.delete(`${connection.carril}-${connection.indice}`);
                    });
                });
                if (edificio.esEstacionamiento && edificio.conexiones.length === 0) {
                    edificio.esEstacionamiento = false;
                }
            });

            for (const key of estadoEscenarios.celdasBloqueadas.keys()) {
                if (key.startsWith(`${deletedStreet.id}:`) || key.startsWith(`${deletedStreet.nombre}:`)) {
                    estadoEscenarios.celdasBloqueadas.delete(key);
                }
            }

            // Eliminar calle
            window.canvasRoadSurface?.cache.invalidate(calle);
            window.calles.splice(index, 1);

            // Eliminar de simulación actual
            if (simulacionActual.calles[index]?.nombre === calle.nombre) {
                simulacionActual.calles.splice(index, 1);
            } else if (simulacionActual.calles.filter(c => c.nombre === calle.nombre).length === 1) {
                simulacionActual.calles = simulacionActual.calles.filter(c => c.nombre !== calle.nombre);
            }
            if (Array.isArray(simulacionActual.conexiones)) {
                simulacionActual.conexiones = simulacionActual.conexiones
                    .filter(connection => connection.origenIdx !== index && connection.destinoIdx !== index)
                    .map(connection => ({
                        ...connection,
                        origenIdx: connection.origenIdx > index ? connection.origenIdx - 1 : connection.origenIdx,
                        destinoIdx: connection.destinoIdx > index ? connection.destinoIdx - 1 : connection.destinoIdx
                    }));
            }

            // Limpiar selección
            window.calleSeleccionada = null;

            // Actualizar selectores
            actualizarSelectorCalles();
            for (const id of ['selectCalle', 'selectCalleEditor']) {
                const selector = document.getElementById(id);
                if (selector) selector.value = '';
            }
            window.cellGeometryIndex?.invalidate(calle);
            window.streetGeometryEditor?.refresh?.();
            document.dispatchEvent(new CustomEvent('street-deleted', { detail: { calle } }));

            // Eliminar sprite en PixiJS si está activo
            if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
                window.pixiApp.sceneManager.calleRenderer?.removeCalleSprite(calle);
                // Actualizar etiquetas cuando se elimina una calle
                window.pixiApp.sceneManager.refreshEtiquetas();
            }

            // Reinicializar intersecciones
            if (window.inicializarIntersecciones) {
                window.inicializarIntersecciones();
            }

            // Renderizar Canvas 2D si existe
            if (window.renderizarCanvas) {
                window.renderizarCanvas();
            }

            console.log(`🗑️ Calle "${calle.nombre}" eliminada`);
        }
    } else if (edificio) {
        const confirmacion = confirm(tr('buildingInspector.confirmDelete', { name: edificio.label }));
        if (!confirmacion) return;

        const index = window.edificios.findIndex(e => e === edificio);
        if (index !== -1) {
            // Deactivate parking and release all owned street mappings before removal.
            window.limpiarConexionesEdificio(edificio);

            // Eliminar edificio
            window.edificios.splice(index, 1);

            // Eliminar de simulación actual
            simulacionActual.edificios = simulacionActual.edificios.filter(e => e.label !== edificio.label);

            // Limpiar selección
            window.edificioSeleccionado = null;

            // Actualizar selector
            actualizarSelectorEdificios();

            // Eliminar sprite en PixiJS si está activo
            if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
                window.pixiApp.sceneManager.edificioRenderer?.removeEdificioSprite(edificio);
            }

            // Renderizar Canvas 2D si existe
            if (window.renderizarCanvas) {
                window.renderizarCanvas();
            }

            console.log(`🗑️ Edificio "${edificio.label}" eliminado`);
            fluviNotify.success('notifications.buildingInspector.deleted', { name: edificio.label });
        }
    }
}

window.eliminarObjetoSeleccionado = eliminarObjetoSeleccionado;

// ==================== GUARDAR SIMULACIÓN ====================

// Old files omit directions; invalid entries are treated as forward without
// trusting the input array's length or values.
function normalizarDireccionesCarriles(directions, lanes) {
    return Array.from({ length: lanes }, (_, lane) => Array.isArray(directions) && directions[lane] === -1 ? -1 : 1);
}

function serializarEdificio(edificio) {
    // A name or artwork never implies functionality. Invalid live parking is
    // exported as decorative, without connections that could be revived later.
    const funcional = edificio.esEstacionamiento === true &&
        window.validarConfiguracionEstacionamiento?.(edificio, edificio.conexiones, edificio.capacidadMaxima) === null;
    edificio = { ...edificio, esEstacionamiento: funcional,
        conexiones: funcional ? edificio.conexiones.map(conexion => ({ ...conexion,
            // Streets are persisted by name, not their transient runtime IDs.
            calleId: (window.calles || []).find(calle => calle.id === conexion.calleId || calle.nombre === conexion.calleId)?.nombre
        })) : [],
        vehiculosActuales: funcional ? (edificio.vehiculosActuales ?? 0) : 0 };
    if (edificio.appearanceMode === 'uploaded-image') {
        return copiarCamposImagenEdificio(edificio);
    }
    if (edificio.geometryType !== 'polygon') return edificio;

    return {
        ...edificio,
        geometryType: 'polygon',
        vertices: Array.isArray(edificio.vertices)
            ? edificio.vertices.map(vertex => ({ x: vertex.x, y: vertex.y }))
            : [],
        appearanceMode: 'polygon'
    };
}

function copiarCamposImagenEdificio(edificio) {
    // Copy persistent image data without consulting live roads. Import decodes
    // images before restoring roads; parking is validated after roads exist.
    const fields = ['id', 'label', 'x', 'y', 'width', 'height', 'angle', 'color',
        'layer', 'interactive', 'esEstacionamiento', 'capacidadMaxima', 'vehiculosActuales',
        'conexiones', 'probabilidadesEntrada', 'probabilidadesSalida',
        'imageData', 'imageNaturalWidth', 'imageNaturalHeight', 'imageRotationConvention'];
    const saved = { appearanceMode: 'uploaded-image' };
    fields.forEach(field => {
        if (edificio[field] !== undefined) saved[field] = edificio[field];
    });
    return saved;
}

async function decodificarImagenEdificio(imageData) {
    const match = typeof imageData === 'string' &&
        /^data:image\/(png|jpeg|webp);base64,([A-Za-z0-9+/]+={0,2})$/i.exec(imageData);
    if (!match || match[2].length % 4 !== 0) throw new Error('Formato de imagen no admitido');
    const size = match[2].length / 4 * 3 - (match[2].endsWith('==') ? 2 : match[2].endsWith('=') ? 1 : 0);
    if (size > window.buildingImageCodec.maxBytes) throw new Error('La imagen no puede superar 5 MB');
    const header = atob(match[2].slice(0, 16));
    const signatures = {
        png: header.startsWith('\x89PNG\r\n\x1a\n'),
        jpeg: header.startsWith('\xff\xd8\xff'),
        webp: header.startsWith('RIFF') && header.slice(8, 12) === 'WEBP',
    };
    if (!signatures[match[1].toLowerCase()]) throw new Error('El contenido no es PNG, JPEG o WebP válido');
    const image = new Image();
    await new Promise((resolve, reject) => {
        image.onload = resolve;
        image.onerror = () => reject(new Error('No se pudo decodificar la imagen'));
        image.src = imageData;
    });
    if (!image.naturalWidth || !image.naturalHeight) throw new Error('Imagen vacía');
    return image;
}

window.buildingImageCodec = { maxBytes: 5 * 1024 * 1024, decode: decodificarImagenEdificio };

function validarImagenEdificioGuardada(saved) {
    if (![saved.x, saved.y, saved.width, saved.height, saved.angle ?? 0].every(Number.isFinite) ||
        saved.width <= 0 || saved.height <= 0) {
        throw new Error('Dimensiones de imagen inválidas');
    }
}

async function restaurarImagenEdificio(edificio) {
    try {
        const saved = copiarCamposImagenEdificio(edificio);
        validarImagenEdificioGuardada(saved);
        const image = await window.buildingImageCodec.decode(saved.imageData);
        return { ...saved, imageElement: image,
            imageNaturalWidth: image.naturalWidth, imageNaturalHeight: image.naturalHeight };
    } catch (error) {
        console.warn(`Edificio con imagen omitido: ${edificio.label || 'sin nombre'}`, error);
        return null;
    }
}

async function restaurarEdificios(edificios) {
    const restored = await Promise.all(edificios.map(async edificio => {
        if (edificio?.appearanceMode === 'uploaded-image') return restaurarImagenEdificio(edificio);
        if (edificio?.geometryType !== 'polygon') return edificio;

        return {
            ...edificio,
            geometryType: 'polygon',
            vertices: Array.isArray(edificio.vertices)
                ? edificio.vertices.map(vertex => ({ x: vertex.x, y: vertex.y }))
                : [],
            appearanceMode: 'polygon'
        };
    }));
    return restored.filter(edificio => edificio !== null);
}

function guardarSimulacion() {
    const nombreActual = simulacionActual.nombre || tr('mapConstructor.defaultSimulationName');
    let nombreSimulacion;
    try {
        nombreSimulacion = prompt(tr('mapConstructor.savePromptTitle'), nombreActual);
    } catch {
        // Electron does not implement window.prompt. Keep the browser path,
        // but use a local dialog when the host cannot show a native prompt.
        mostrarNombreSimulacion(nombreActual);
        return;
    }
    guardarSimulacionConNombre(nombreSimulacion);
}

function mostrarNombreSimulacion(nombreActual) {
    const existente = document.getElementById('saveSimulationDialog');
    if (existente) {
        existente.querySelector('input').focus();
        return;
    }
    const dialogo = document.createElement('dialog');
    dialogo.id = 'saveSimulationDialog';
    dialogo.className = 'p-0 border-0 rounded shadow';
    dialogo.style.width = 'min(440px, 90vw)';
    dialogo.setAttribute('aria-labelledby', 'saveSimulationTitle');
    dialogo.innerHTML = `
        <form method="dialog" class="modal-content">
            <div class="modal-header">
                <h5 class="modal-title" id="saveSimulationTitle"></h5>
            </div>
            <div class="modal-body">
                <input id="saveSimulationName" class="form-control" required
                    aria-labelledby="saveSimulationTitle" autocomplete="off">
            </div>
            <div class="modal-footer">
                <button type="button" class="btn btn-secondary" value="cancel"></button>
                <button class="btn btn-primary" value="save"></button>
            </div>
        </form>`;
    dialogo.querySelector('h5').textContent = tr('mapConstructor.savePromptTitle');
    dialogo.querySelector('[value="cancel"]').textContent = tr('common.cancel');
    dialogo.querySelector('[value="cancel"]').addEventListener('click', () => dialogo.close('cancel'));
    dialogo.querySelector('[value="save"]').textContent = tr('mapConstructor.saveSimulation');
    const input = dialogo.querySelector('input');
    input.value = nombreActual;
    dialogo.addEventListener('close', () => {
        dialogo.remove();
        if (dialogo.returnValue === 'save') guardarSimulacionConNombre(input.value);
    }, { once: true });
    document.body.appendChild(dialogo);
    dialogo.showModal();
    input.focus();
    input.select();
}

function guardarSimulacionConNombre(nombreSimulacion) {
    if (!nombreSimulacion) return;

    simulacionActual.nombre = nombreSimulacion;

    // Recopilar datos actuales
    const datosSimulacion = {
        version: "1.0",
        nombre: nombreSimulacion,
        fecha: new Date().toISOString(),
        calles: window.calles ? window.calles.map(calle => ({
            nombre: calle.nombre,
            tamano: calle.tamano,
            tipo: calle.tipo.nombre || calle.tipo,
            x: calle.x,
            y: calle.y,
            angulo: calle.angulo,
            probabilidadGeneracion: calle.probabilidadGeneracion,
            carriles: calle.carriles,
            laneDirections: normalizarDireccionesCarriles(calle.laneDirections, calle.carriles),
            laneGenerationEnabled: Array.from({ length: calle.carriles }, (_, lane) => calle.laneGenerationEnabled?.[lane] !== false),
            uTurnEnabled: calle.uTurnEnabled === true,
            probabilidadSaltoDeCarril: calle.probabilidadSaltoDeCarril,
            // Guardar vértices si existen
            vertices: calle.vertices || [],
            esCurva: calle.esCurva || false,
            ...(calle.geometryType === 'roundabout' ? {
                geometryType: 'roundabout', innerRadius: calle.innerRadius, startAngle: calle.startAngle
            } : {}),
            ...(calle.bezierGeometry ? {
                bezierGeometry: true,
                endX: calle.endX,
                endY: calle.endY,
                bezierControls: (calle.bezierControls || []).map(control => ({ x: control.x, y: control.y })),
                ...(calle.bezierSegments ? { bezierSegments: calle.bezierSegments.map(segment => ({
                    controls: segment.controls.map(control => ({ x: control.x, y: control.y })),
                    end: { x: segment.end.x, y: segment.end.y }
                })) } : {})
            } : {})
        })) : [],
        conexiones: window.conexiones ? window.conexiones.map(c => {
            // Encontrar los índices de las calles origen y destino
            const origenIdx = window.calles.findIndex(calle => calle === c.origen);
            const destinoIdx = window.calles.findIndex(calle => calle === c.destino);

            return {
                origenIdx,
                destinoIdx,
                tipo: c.tipo === 'lineal' ? 'LINEAL' : (c.tipo === 'incorporacion' ? 'INCORPORACION' : 'PROBABILISTICA'),
                detalles: [{
                    carrilOrigen: c.carrilOrigen,
                    carrilDestino: c.carrilDestino,
                    posOrigen: c.posOrigen,
                    posDestino: c.posDestino,
                    probabilidad: c.probabilidadTransferencia
                }]
            };
        }) : [],
        edificios: window.edificios ? window.edificios.map(serializarEdificio) : [],
        backgroundAreas: window.backgroundAreas || [],
        imagenReferencia: window.referenceImage ? {
            ...(window.referenceImage.url ? { url: window.referenceImage.url } : { dataUrl: window.referenceImage.dataUrl }),
            x: window.referenceImage.x,
            y: window.referenceImage.y,
            width: window.referenceImage.width,
            height: window.referenceImage.height,
            rotation: window.referenceImage.rotation || 0,
            visible: window.referenceImage.visible,
            opacity: window.referenceImage.opacity,
            locked: window.referenceImage.locked
        } : null,
        // Guardar configuración de tiempo virtual si está disponible
        configuracionTiempo: window.tiempoToJSON ? window.tiempoToJSON() : null,
        lluviaAleatoria: window.lluviaAleatoriaToJSON?.(),
        // Preferencia visual del mapa (color de fondo elegido en Personalización)
        personalizacion: {
            fondoMapa: window.mapBackgroundPreferenceToJSON ? window.mapBackgroundPreferenceToJSON() : null
        }
    };

    // Convertir a JSON
    const jsonString = JSON.stringify(datosSimulacion, null, 2);

    // Crear blob y descargar
    const blob = new Blob([jsonString], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `${nombreSimulacion.replace(/\s+/g, '_')}.json`;
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    URL.revokeObjectURL(url);

    console.log(`💾 Simulación "${nombreSimulacion}" guardada`);
    window.fluviNotify.success('notifications.map.saved', { name: nombreSimulacion });
}

// ==================== CARGAR SIMULACIÓN ====================

function cargarSimulacion(event) {
    const file = event.target.files[0];
    if (!file) return;

    const requestVersion = simulationVersion;
    const reader = new FileReader();

    reader.onload = async (e) => {
        try {
            if (requestVersion !== simulationVersion) return;
            let datosSimulacion;
            try {
                datosSimulacion = JSON.parse(e.target.result);
            } catch {
                throw new Error(tr('mapConstructor.invalidJson'));
            }

            // Validar estructura
            if (!datosSimulacion.calles || !Array.isArray(datosSimulacion.calles)) {
                throw new Error(tr('mapConstructor.invalidFormat'));
            }

            // Confirmar carga
            const confirmacion = confirm(tr('mapConstructor.loadConfirm', { name: datosSimulacion.nombre }));
            if (!confirmacion) return;

            // Limpiar simulación actual
            limpiarSimulacionActual();
            const loadVersion = simulationVersion;
            if (Array.isArray(datosSimulacion.backgroundAreas)) {
                window.backgroundAreas.push(...datosSimulacion.backgroundAreas);
            }
            if (datosSimulacion.imagenReferencia) {
                await window.setReferenceImage(datosSimulacion.imagenReferencia);
                if (loadVersion !== simulationVersion) return;
            }
            const edificiosRestaurados = Array.isArray(datosSimulacion.edificios)
                ? await restaurarEdificios(datosSimulacion.edificios) : [];
            // Image decoding must never install an older map after New/Load.
            if (loadVersion !== simulationVersion) return;

            // Cargar calles (silenciosamente, sin alertas individuales)
            let callesExitosas = 0;
            let callesFallidas = 0;
            // Preserve JSON indexes even when an invalid street is omitted.
            const callesPorIndiceGuardado = [];

            datosSimulacion.calles.forEach((calleData, savedIndex) => {
                const roundabout = calleData.geometryType === 'roundabout';
                const geometry = roundabout ? window.roundaboutStreet?.validate?.({
                    geometryType: 'roundabout', tipo: 'conexion', x: calleData.x, y: calleData.y,
                    innerRadius: calleData.innerRadius, startAngle: calleData.startAngle,
                    carriles: calleData.carriles
                }) : null;
                if (roundabout && (!geometry?.valid || calleData.tipo?.toLowerCase() !== 'conexion')) {
                    callesFallidas++;
                    return;
                }
                const exito = agregarCalle(
                    calleData.nombre,
                    roundabout ? geometry.cells : calleData.tamano,
                    calleData.tipo.toUpperCase(),
                    calleData.x,
                    calleData.y,
                    calleData.angulo,
                    calleData.probabilidadGeneracion,
                    calleData.carriles,
                    calleData.probabilidadSaltoDeCarril,
                    true  // silencioso = true
                );

                if (exito) {
                    callesExitosas++;
                    const calleCreada = window.calles[window.calles.length - 1];
                    callesPorIndiceGuardado[savedIndex] = calleCreada;
                    calleCreada.laneDirections = normalizarDireccionesCarriles(calleData.laneDirections, calleCreada.carriles);
                    calleCreada.laneGenerationEnabled = Array.from({ length: calleCreada.carriles }, (_, lane) => calleData.laneGenerationEnabled?.[lane] !== false);
                    calleCreada.uTurnEnabled = calleData.uTurnEnabled === true;
                    if (roundabout) {
                        Object.assign(calleCreada, { geometryType: 'roundabout', innerRadius: calleData.innerRadius,
                            startAngle: calleData.startAngle, tamano: geometry.cells, vertices: [], esCurva: false });
                        window.cellGeometryIndex?.invalidate?.(calleCreada);
                    } else if (calleCreada && calleData.bezierGeometry &&
                        (Array.isArray(calleData.bezierSegments) || Array.isArray(calleData.bezierControls))) {
                        const proposed = { ...calleCreada, esCurva: true, bezierGeometry: true,
                            endX: calleData.endX, endY: calleData.endY,
                            bezierControls: (calleData.bezierControls || []).map(control => ({ x: control.x, y: control.y })),
                            ...(Array.isArray(calleData.bezierSegments) ? { bezierSegments: calleData.bezierSegments.map(segment => ({
                                controls: Array.isArray(segment?.controls) ? segment.controls.map(control => ({ x: control?.x, y: control?.y })) : null,
                                end: { x: segment?.end?.x, y: segment?.end?.y }
                            })) } : {}) };
                        const geometry = window.streetBezier?.validate(proposed);
                        if (geometry?.valid && (geometry.cells === calleCreada.tamano || Array.isArray(proposed.bezierSegments))) {
                            if (geometry.cells !== calleCreada.tamano) {
                                if (window.editorCalles?.aplicarNuevasDimensiones) {
                                    window.editorCalles.aplicarNuevasDimensiones(calleCreada, geometry.cells, calleCreada.carriles);
                                } else {
                                    calleCreada.arreglo = calleCreada.arreglo.map(lane => Array.from({ length: geometry.cells }, (_, index) => lane[index] ?? 0));
                                    calleCreada.celulasEsperando = calleCreada.celulasEsperando.map(lane => Array.from({ length: geometry.cells }, (_, index) => lane[index] ?? false));
                                }
                                proposed.tamano = geometry.cells;
                            }
                            Object.assign(calleCreada, proposed);
                            calleCreada.vertices = [];
                        }
                    } else if (calleCreada && calleData.vertices?.length > 0) {
                        calleCreada.vertices = calleData.vertices;
                        calleCreada.esCurva = calleData.esCurva || false;
                    }
                } else {
                    callesFallidas++;
                }
            });

            // Cargar edificios si existen
            if (datosSimulacion.edificios && Array.isArray(datosSimulacion.edificios)) {
                window.edificios = edificiosRestaurados;

                // Restore only explicit, fully valid parking after current roads
                // exist. Disable all candidates first so invalid saved buildings
                // cannot reserve cells or leave partial mappings behind.
                const parkingGuardado = window.edificios.map(edificio => ({
                    edificio, activo: edificio.esEstacionamiento === true,
                    conexiones: edificio.conexiones, ocupacion: edificio.vehiculosActuales ?? 0
                }));
                parkingGuardado.forEach(({ edificio }) => {
                    edificio.esEstacionamiento = false;
                    edificio.conexiones = [];
                    edificio.vehiculosActuales = 0;
                });
                parkingGuardado.forEach(({ edificio, activo, conexiones, ocupacion }) => {
                    if (!activo) return;
                    const candidato = { ...edificio, vehiculosActuales: ocupacion };
                    const error = window.validarConfiguracionEstacionamiento(candidato, conexiones, edificio.capacidadMaxima);
                    if (error) {
                        console.warn(`Estacionamiento «${edificio.label}» omitido: ${error}`);
                        return;
                    }
                    edificio.vehiculosActuales = ocupacion;
                    window.configurarEstacionamiento(edificio, conexiones, edificio.capacidadMaxima);
                });

                // IMPORTANTE: Actualizar selector de edificios después de cargar
                actualizarSelectorEdificios();

                // IMPORTANTE: Renderizar inmediatamente para mostrar los edificios
                if (window.renderizarCanvas) {
                    window.renderizarCanvas();
                }

                console.log(`✅ ${window.edificios.length} edificios cargados, selector actualizado y renderizados`);
            }

            window.uTurnControls?.refresh();
            window.lluviaAleatoriaFromJSON?.(datosSimulacion.lluviaAleatoria);

            // Restaurar el color de fondo del mapa (mapas antiguos usan Cielo).
            window.mapBackgroundPreferenceFromJSON?.(datosSimulacion.personalizacion?.fondoMapa);

            // Cargar configuración de tiempo virtual si existe
            if (datosSimulacion.configuracionTiempo && window.tiempoFromJSON) {
                window.tiempoFromJSON(datosSimulacion.configuracionTiempo);
                console.log(`⏰ Configuración de tiempo virtual cargada`);
            } else {
                console.log(`⏰ No se encontró configuración de tiempo, usando valores por defecto`);
            }
            const timestamp = document.getElementById('infoSimulatedDateTime');
            if (timestamp && window.obtenerTimestampVirtual) timestamp.textContent = window.obtenerTimestampVirtual();
            window.actualizarDisplayTiempoSimulador?.();

            // Cargar conexiones (en segundo paso para asegurar que las calles existan)
            setTimeout(() => {
                    if (loadVersion !== simulationVersion) return;
                    // Asegurarse de que la clase ConexionCA y los tipos estén disponibles
                    if (!window.ConexionCA || !window.TIPOS_CONEXION) {
                        console.error("❌ ConexionCA o TIPOS_CONEXION no están disponibles");
                        return;
                    }

                    const conexionesCreadas = [];

                    // Crear cada conexión individualmente desde los detalles del JSON
                    (Array.isArray(datosSimulacion.conexiones) ? datosSimulacion.conexiones : []).forEach(conexionData => {
                        const origen = callesPorIndiceGuardado[conexionData.origenIdx];
                        const destino = callesPorIndiceGuardado[conexionData.destinoIdx];

                        if (!origen || !destino) {
                            console.warn(`⚠️ Conexión omitida: calles no encontradas`);
                            return;
                        }

                        // Verificar que haya detalles
                        if (!conexionData.detalles || conexionData.detalles.length === 0) {
                            console.warn(`⚠️ Conexión omitida: no hay detalles`);
                            return;
                        }

                        // Mapear tipo string a constante
                        let tipoConexion = window.TIPOS_CONEXION.LINEAL;
                        if (conexionData.tipo === "INCORPORACION") {
                            tipoConexion = window.TIPOS_CONEXION.INCORPORACION;
                        } else if (conexionData.tipo === "PROBABILISTICA") {
                            tipoConexion = window.TIPOS_CONEXION.PROBABILISTICA;
                        }

                        // Crear UNA conexión por cada detalle guardado
                        conexionData.detalles.forEach(detalle => {
                            // Crear instancia de ConexionCA directamente con los datos exactos del JSON
                            const nuevaConexion = new window.ConexionCA(
                                origen,
                                destino,
                                detalle.carrilOrigen,
                                detalle.carrilDestino,
                                detalle.posOrigen !== undefined ? detalle.posOrigen : -1,
                                detalle.posDestino !== undefined ? detalle.posDestino : 0,
                                detalle.probabilidad !== undefined ? detalle.probabilidad : 1.0,
                                tipoConexion
                            );

                            // Agregar a la lista temporal
                            conexionesCreadas.push(nuevaConexion);

                            console.log(`📥 Conexión cargada: ${origen.nombre}[C${detalle.carrilOrigen}] → ${destino.nombre}[C${detalle.carrilDestino}] (${conexionData.tipo})`);
                        });
                    });

                    // Registrar todas las conexiones creadas
                    if (typeof window.registrarConexiones === 'function') {
                        window.registrarConexiones(conexionesCreadas);
                    }

                    // Agregar a window.conexiones
                    if (!window.conexiones) {
                        window.conexiones = [];
                    }
                    window.conexiones.push(...conexionesCreadas);

                    console.log(`✅ Total de conexiones cargadas: ${conexionesCreadas.length}`);

                    // Inicializar intersecciones
                    if (window.inicializarIntersecciones) {
                        window.inicializarIntersecciones();
                    }

                    if (window.construirMapaIntersecciones) {
                        window.construirMapaIntersecciones();
                    }

                    // Re-renderizar todo en PixiJS si está activo
                    if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
                        console.log('🎨 Re-renderizando simulación cargada en PixiJS');
                        window.pixiApp.sceneManager.renderAll();

                        // Forzar actualización de etiquetas si están habilitadas
                        if (window.pixiApp.sceneManager.uiRenderer) {
                            console.log('🏷️ Actualizando etiquetas después de cargar simulación');
                            window.pixiApp.sceneManager.uiRenderer.updateEtiquetas(window.calles);
                        }
                    }

                    // Renderizar Canvas 2D si existe
                    if (window.renderizarCanvas) {
                        window.renderizarCanvas();
                    }

                    console.log(`✅ Simulación "${datosSimulacion.nombre}" cargada completamente`);
                }, 100);

            simulacionActual = datosSimulacion;
            window.simulacionActual = simulacionActual;

            // Mostrar resumen de la carga
            const edificiosCargados = window.edificios ? window.edificios.length : 0;
            const conexionesCargadas = datosSimulacion.conexiones ? datosSimulacion.conexiones.length : 0;
            const edificiosOmitidos = (datosSimulacion.edificios?.length || 0) - edificiosRestaurados.length;
            window.fluviNotify.success('notifications.map.loaded', {
                name: datosSimulacion.nombre,
                streets: callesExitosas,
                buildings: edificiosCargados,
                connections: conexionesCargadas
            });
            if (callesFallidas > 0 || edificiosOmitidos > 0) {
                window.fluviNotify.warning('notifications.map.loadedOmissions', {
                    streets: callesFallidas,
                    buildings: edificiosOmitidos
                });
            }

            console.log(`✅ Simulación "${datosSimulacion.nombre}" cargada completamente`);

        } catch (error) {
            console.error("❌ Error al cargar simulación:", error);
            window.fluviNotify.error('notifications.map.loadFailed', { reason: error.message });
        }
    };

    reader.readAsText(file);

    // Resetear input
    event.target.value = '';
}

// ==================== NUEVA SIMULACIÓN ====================

function nuevaSimulacion() {
    const confirmacion = confirm(tr('mapConstructor.newConfirm'));
    if (!confirmacion) return;

    limpiarSimulacionActual();

    simulacionActual = {
        nombre: tr('mapConstructor.defaultSimulationName'),
        calles: [],
        conexiones: [],
        edificios: []
    };
    window.simulacionActual = simulacionActual;

    window.fluviNotify.success('notifications.map.created');
}

// ==================== LIMPIAR SIMULACIÓN ====================

function limpiarSimulacionActual() {
    window.bulkStreetEditor?.clear();
    simulationVersion++;
    window.drawBuildingTool?.deactivate();
    window.streetEditPause?.();
    referenceImageRequest++;
    window.referenceImage = null;
    window.referenceImageEditor?.sync();
    window.restablecerSesionEscenarios?.();
    // Limpiar calles
    if (window.calles) {
        window.calles.length = 0;
    }

    // Limpiar conexiones
    if (window.conexiones) {
        window.conexiones.length = 0;
    }

    // Limpiar intersecciones
    if (window.intersecciones) {
        window.intersecciones.length = 0;
    }

    // Limpiar edificios
    if (window.edificios) {
        window.edificios.length = 0;
    }

    // Las áreas de fondo pertenecen al mapa anterior. Conservar el arreglo
    // compartido, pero quitar sus zonas antes de cualquier renderizado.
    if (window.backgroundAreas) {
        window.backgroundAreas.length = 0;
    }

    // Limpiar selección
    window.calleSeleccionada = null;
    window.edificioSeleccionado = null;
    const selectCalleConfig = document.getElementById('selectCalle');
    if (selectCalleConfig) {
        selectCalleConfig.value = '';
        selectCalleConfig.dispatchEvent(new Event('change'));
    }

    window.cellGeometryIndex?.clear?.();
    window.canvasRoadSurface?.cache.clear();
    window.resetSimulationMetrics?.();
    window.resetSimulationInfo?.();
    // La personalización pertenece al mapa: una vista nueva vuelve a Cielo.
    window.mapBackgroundPreference?.reset?.();
    if (typeof limpiarInfoEscenarioActual === 'function') limpiarInfoEscenarioActual();

    // Actualizar selectores
    actualizarSelectorCalles();
    actualizarSelectorEdificios();

    // Limpiar PixiJS si está activo
    if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
        console.log('🧹 Limpiando escena de PixiJS');
        window.pixiApp.sceneManager.clearAll();
    }

    // Renderizar Canvas 2D si existe
    redrawReferenceImage();
    if (window.renderizarCanvas) {
        window.renderizarCanvas();
    }

    console.log("🧹 Simulación limpiada (calles, conexiones, intersecciones y edificios)");
}

// ==================== GESTIÓN DE CONEXIONES ====================

let conexionEditandoIndex = -1;
let handlerConfirmarEdicion = null; // Variable global para el handler del botón confirmar
let handlerCambioTipo = null; // Variable global para el handler del select tipo

// Toggle para mostrar/ocultar lista de conexiones
function toggleListaConexiones() {
    const container = document.getElementById('listaConexionesContainer');
    const btn = document.getElementById('btnMostrarListaConexiones');

    if (container.style.display === 'none') {
        actualizarListaConexiones(window.calleSeleccionada);
        container.style.display = 'block';
        btn.textContent = tr('streetConnection.list.hide');
    } else {
        container.style.display = 'none';
        btn.textContent = tr('streetConnection.list.show');
    }
}

// Actualizar la lista de conexiones en el UI
// Si se proporciona calleSeleccionada, solo muestra conexiones donde la calle es origen o destino
function actualizarListaConexiones(calleSeleccionada = null) {
    const listaDiv = document.getElementById('listaConexiones');
    const searchInput = document.getElementById('linkSearchInput');
    const query = searchInput ? searchInput.value.trim().toLocaleLowerCase() : '';
    listaDiv.innerHTML = '';

    // Keep the list live as the user types; a query searches the complete saved
    // mapping set rather than being constrained by the currently selected street.
    if (searchInput) {
        searchInput.oninput = () => actualizarListaConexiones(calleSeleccionada);
    }

    const emptyItem = (key, params) => {
        const item = document.createElement('div');
        item.className = 'list-group-item text-muted text-center';
        item.textContent = tr(key, params);
        return item;
    };

    if (!window.conexiones || window.conexiones.length === 0) {
        listaDiv.append(emptyItem('streetConnection.list.empty'));
        return;
    }

    // Filtrar conexiones si hay una calle seleccionada
    let conexionesFiltradas = window.conexiones;
    if (calleSeleccionada && !query) {
        conexionesFiltradas = window.conexiones.filter(conexion => {
            if (!conexion || !conexion.origen || !conexion.destino) return false;
            return conexion.origen === calleSeleccionada || conexion.destino === calleSeleccionada;
        });

        // Mostrar mensaje si la calle seleccionada no tiene conexiones
        if (conexionesFiltradas.length === 0) {
            listaDiv.append(emptyItem('streetConnection.list.selectedEmpty', {
                name: calleSeleccionada.nombre,
            }));
            console.log(`📋 Calle "${calleSeleccionada.nombre}" no tiene conexiones`);
            return;
        }
    }

    // Mostrar encabezado si hay filtro activo
    if (calleSeleccionada && !query) {
        const header = document.createElement('div');
        header.className = 'list-group-item list-group-item-info';
        header.textContent = tr('streetConnection.list.header', {
            name: calleSeleccionada.nombre,
        });
        listaDiv.appendChild(header);
    }

    conexionesFiltradas = conexionesFiltradas.filter(conexion => {
        if (!conexion || !conexion.origen || !conexion.destino) return false;
        if (!query) return true;
        const tipo = conexion.tipo || 'lineal';
        const searchable = [
            conexion.origen.nombre,
            conexion.destino.nombre,
            tipo,
            etiquetaTipoConexion(tipo),
            conexion.carrilOrigen + 1,
            conexion.carrilDestino + 1,
            conexion.posOrigen == null ? '' : conexion.posOrigen + 1,
            conexion.posDestino == null ? '' : conexion.posDestino + 1
        ].join(' ').toLocaleLowerCase();
        return searchable.includes(query);
    });

    if (query && conexionesFiltradas.length === 0) {
        listaDiv.append(emptyItem('streetConnection.list.noMatches'));
        return;
    }

    conexionesFiltradas.forEach((conexion) => {
        if (!conexion || !conexion.origen || !conexion.destino) return;

        // Obtener el índice real de la conexión en el array global
        const indexReal = window.conexiones.indexOf(conexion);

        const origenNombre = conexion.origen.nombre || tr('streetConnection.list.unnamedStreet', { index: indexReal });
        const destinoNombre = conexion.destino.nombre || tr('streetConnection.list.unnamedStreet', { index: indexReal });

        const tipoIcono = tipoConexionUI(conexion.tipo).icon;

        const item = document.createElement('div');
        item.className = 'list-group-item list-group-item-action d-flex justify-content-between align-items-center';
        const incompatible = window.isConnectionDirectionCompatible?.(conexion) === false;
        if (incompatible) {
            item.classList.add('list-group-item-warning');
            item.title = tr('streetConnection.list.incompatibleTitle');
        }

        const details = document.createElement('div');
        details.className = 'small';
        const sourceName = document.createElement('strong');
        sourceName.textContent = origenNombre;
        const destinationName = document.createElement('strong');
        destinationName.textContent = destinoNombre;
        const laneLabel = tr('streetConnection.list.laneShort');
        details.append(
            `${tipoIcono} `,
            sourceName,
            ` [${laneLabel}${conexion.carrilOrigen + 1}] → `,
            destinationName,
            ` [${laneLabel}${conexion.carrilDestino + 1}]`,
        );

        if (conexion.tipo === 'probabilistica') {
            const prob = Math.round(conexion.probabilidadTransferencia * 100);
            const badge = document.createElement('span');
            badge.className = 'badge bg-secondary';
            badge.textContent = `${prob}%`;
            details.append(' ', badge);
        }
        if (incompatible) {
            const badge = document.createElement('span');
            badge.className = 'badge bg-warning text-dark';
            badge.textContent = tr('streetConnection.list.incompatibleBadge');
            details.append(' ', badge);
        }

        const actions = document.createElement('div');
        actions.className = 'btn-group btn-group-sm';
        actions.setAttribute('role', 'group');
        const edit = document.createElement('button');
        edit.className = 'btn btn-outline-warning btn-sm';
        edit.setAttribute('onclick', `editarConexionDesdeLista(${indexReal})`);
        edit.title = tr('streetConnection.list.edit');
        edit.setAttribute('aria-label', tr('streetConnection.list.edit'));
        edit.textContent = '✏️';
        const remove = document.createElement('button');
        remove.className = 'btn btn-outline-danger btn-sm';
        remove.setAttribute('onclick', `eliminarConexion(${indexReal})`);
        remove.title = tr('streetConnection.list.delete');
        remove.setAttribute('aria-label', tr('streetConnection.list.delete'));
        remove.textContent = '🗑️';
        actions.append(edit, remove);

        item.append(details, actions);
        listaDiv.appendChild(item);
    });

    const mensajeLog = calleSeleccionada
        ? `📋 Conexiones de "${calleSeleccionada.nombre}": ${conexionesFiltradas.length} de ${window.conexiones.length} totales`
        : `📋 Lista de conexiones actualizada: ${window.conexiones.length} conexiones`;
    console.log(mensajeLog);
}

document.addEventListener('street-lane-directions-changed', () => {
    const list = document.getElementById('listaConexionesContainer');
    if (list?.style.display !== 'none') actualizarListaConexiones(window.calleSeleccionada);
});

// The map-first editor is loaded after this script. Preserve the legacy modal
// as a fallback for pages/builds where that tool is unavailable.
function editarConexionDesdeLista(index) {
    const conexion = window.conexiones && window.conexiones[index];
    if (!conexion) {
        fluviNotify.error('streetConnection.list.notFound');
        return;
    }
    if (window.createLinkTool && typeof window.createLinkTool.edit === 'function') {
        window.createLinkTool.edit(conexion);
        return;
    }
    editarConexion(index);
}

// Función para poblar el modal de edición con datos de UNA conexión probabilística
function poblarEdicionProbabilistica(conexion) {
    const origen = conexion.origen;
    const destino = conexion.destino;

    // Poblar selector de carril origen (solo lectura, no se puede cambiar)
    const selectCarrilOrigen = document.getElementById('editSelectCarrilOrigenProb');
    if (selectCarrilOrigen) {
        selectCarrilOrigen.replaceChildren(
            ...Array.from({ length: origen.carriles }, (_, carril) => opcionCarril(carril)),
        );
        selectCarrilOrigen.value = conexion.carrilOrigen;
        selectCarrilOrigen.disabled = true; // No permitir cambiar el carril origen
    }

    // Generar formulario SOLO para esta conexión individual
    const contenedor = document.getElementById('editContenedorDistribucionesProbabilisticas');

    const info = document.createElement('div');
    info.className = 'alert alert-info small mb-3';
    info.textContent = tr('streetConnection.legacy.editIndividual', {
        sourceLane: conexion.carrilOrigen + 1,
        destinationLane: conexion.carrilDestino + 1,
    });

    const wrapper = document.createElement('div');
    wrapper.className = 'mb-3';
    const heading = document.createElement('label');
    heading.className = 'form-label fw-bold';
    heading.textContent = tr('streetConnection.legacy.editConfigTitle');
    const row = document.createElement('div');
    row.className = 'row g-2';

    const selectCarril = document.createElement('select');
    selectCarril.className = 'form-select form-select-sm';
    selectCarril.id = 'editCarrilDestinoSalidaUnica';
    selectCarril.disabled = true;
    const laneOption = opcionCarril(conexion.carrilDestino);
    selectCarril.append(laneOption);

    const probabilidadInput = document.createElement('input');
    probabilidadInput.type = 'number';
    probabilidadInput.className = 'form-control form-control-sm';
    probabilidadInput.id = 'editProbSalidaUnica';
    probabilidadInput.placeholder = '0-100';
    probabilidadInput.min = '0';
    probabilidadInput.max = '100';
    probabilidadInput.step = '1';
    probabilidadInput.value = String(conexion.probabilidadTransferencia * 100);

    const posOrigenInput = document.createElement('input');
    posOrigenInput.type = 'number';
    posOrigenInput.className = 'form-control form-control-sm';
    posOrigenInput.id = 'editPosOrigenSalidaUnica';
    posOrigenInput.placeholder = `1-${origen.tamano}`;
    posOrigenInput.min = '1';
    posOrigenInput.max = String(origen.tamano);
    posOrigenInput.value = String((conexion.posOrigen === -1 ? origen.tamano - 1 : conexion.posOrigen) + 1);

    const posDestinoInput = document.createElement('input');
    posDestinoInput.type = 'number';
    posDestinoInput.className = 'form-control form-control-sm';
    posDestinoInput.id = 'editPosDestinoSalidaUnica';
    posDestinoInput.placeholder = `1-${destino.tamano}`;
    posDestinoInput.min = '1';
    posDestinoInput.max = String(destino.tamano);
    posDestinoInput.value = String(conexion.posDestino + 1);

    row.append(
        campoConexion(tr('streetConnection.legacy.destinationLane'), selectCarril, tr('streetConnection.legacy.cannotChange')),
        campoConexion(tr('streetConnection.legacy.probability'), probabilidadInput, tr('streetConnection.legacy.probabilityHelp')),
        campoConexion(tr('streetConnection.legacy.sourcePosition'), posOrigenInput, tr('streetConnection.legacy.sourcePositionHelp', { max: origen.tamano })),
        campoConexion(tr('streetConnection.legacy.destinationPosition'), posDestinoInput, tr('streetConnection.legacy.destinationPositionHelp', { max: destino.tamano })),
    );
    wrapper.append(heading, row);

    const note = document.createElement('div');
    note.className = 'alert alert-warning small mt-2 mb-0';
    note.textContent = tr('streetConnection.legacy.editNote');

    contenedor.replaceChildren(info, wrapper, note);
}

// Editar una conexión existente
function editarConexion(index) {
    if (!window.conexiones || index < 0 || index >= window.conexiones.length) {
        fluviNotify.error('streetConnection.list.notFound');
        return;
    }

    const conexion = window.conexiones[index];
    conexionEditandoIndex = index;

    // LIMPIAR FORMULARIO - Remover clases de validación de intentos anteriores
    const selectCarrilDestino = document.getElementById('editSelectCarrilDestinoIncorp');
    const inputPosInicial = document.getElementById('editInputPosInicial');
    const selectCarrilOrigen = document.getElementById('editSelectCarrilOrigenProb');

    if (selectCarrilDestino) selectCarrilDestino.classList.remove('is-invalid');
    if (inputPosInicial) inputPosInicial.classList.remove('is-invalid');
    if (selectCarrilOrigen) selectCarrilOrigen.classList.remove('is-invalid');

    // Limpiar campos de probabilística si existen
    const probInputs = document.querySelectorAll('#editCamposProbabilistica input, #editCamposProbabilistica select');
    probInputs.forEach(input => input.classList.remove('is-invalid'));

    // Mostrar información de la conexión
    const infoSpan = document.getElementById('editConexionInfo');
    infoSpan.textContent = `${conexion.origen.nombre} → ${conexion.destino.nombre}`;

    // Configurar tipo de conexión
    const selectTipo = document.getElementById('editSelectTipoConexion');
    let tipo = 'LINEAL';
    if (conexion.tipo === 'incorporacion') tipo = 'INCORPORACION';
    else if (conexion.tipo === 'probabilistica') tipo = 'PROBABILISTICA';
    selectTipo.value = tipo;

    // Mostrar campos según tipo
    const camposIncorp = document.getElementById('editCamposIncorporacion');
    const camposProb = document.getElementById('editCamposProbabilistica');

    camposIncorp.style.display = 'none';
    camposProb.style.display = 'none';

    if (tipo === 'INCORPORACION') {
        camposIncorp.style.display = 'block';

        // Poblar selector de carril destino
        const selectCarrilDestino = document.getElementById('editSelectCarrilDestinoIncorp');
        if (selectCarrilDestino) {
            selectCarrilDestino.replaceChildren(
                ...Array.from({ length: conexion.destino.carriles }, (_, carril) => opcionCarril(carril)),
            );
            selectCarrilDestino.value = conexion.carrilDestino;
        }

        // Mostrar posición sumando +1 para que sea intuitivo (contar desde 1)
        document.getElementById('editInputPosInicial').value = (conexion.posDestino || 0) + 1;
    } else if (tipo === 'PROBABILISTICA') {
        camposProb.style.display = 'block';
        // Poblar selector de carril origen y formularios de distribución
        poblarEdicionProbabilistica(conexion);
    }

    // Configurar evento de cambio de tipo
    // Remover handler anterior si existe
    if (handlerCambioTipo !== null) {
        selectTipo.removeEventListener('change', handlerCambioTipo);
    }

    // Crear y guardar el nuevo handler
    handlerCambioTipo = function() {
        camposIncorp.style.display = this.value === 'INCORPORACION' ? 'block' : 'none';
        camposProb.style.display = this.value === 'PROBABILISTICA' ? 'block' : 'none';
    };

    selectTipo.addEventListener('change', handlerCambioTipo);

    // Configurar botón de confirmación
    const btnConfirmar = document.getElementById('btnConfirmarEditarConexion');

    // Remover el handler anterior si existe
    if (handlerConfirmarEdicion !== null) {
        btnConfirmar.removeEventListener('click', handlerConfirmarEdicion);
    }

    // Crear y guardar el nuevo handler
    handlerConfirmarEdicion = () => {
        guardarCambiosConexion(index);
    };

    // Agregar el nuevo handler
    btnConfirmar.addEventListener('click', handlerConfirmarEdicion);

    // Abrir modal
    const modalEditElement = document.getElementById('modalEditarConexion');
    const modal = new bootstrap.Modal(modalEditElement);

    // Agregar listener para limpiar el foco cuando se cierre el modal
    modalEditElement.addEventListener('hidden.bs.modal', function handleEditModalHidden() {
        // Remover el foco de cualquier elemento dentro del modal
        if (document.activeElement && modalEditElement.contains(document.activeElement)) {
            document.activeElement.blur();
        }
        // Remover este listener para evitar acumulación
        modalEditElement.removeEventListener('hidden.bs.modal', handleEditModalHidden);
    });

    modal.show();
}

// Guardar cambios en una conexión (modifica directamente la conexión existente)
function guardarCambiosConexion(index) {
    if (!window.conexiones || index < 0 || index >= window.conexiones.length) {
        fluviNotify.error('streetConnection.errors.saveFailed');
        return;
    }

    const conexion = window.conexiones[index];
    const tipoNuevo = document.getElementById('editSelectTipoConexion').value;
    const previous = { tipo: conexion.tipo, carrilOrigen: conexion.carrilOrigen, carrilDestino: conexion.carrilDestino,
        posOrigen: conexion.posOrigen, posDestino: conexion.posDestino, probabilidadTransferencia: conexion.probabilidadTransferencia };

    // Guardar carril origen actual para mover en conexionesSalida si cambia
    const carrilOrigenAntiguo = conexion.carrilOrigen;

    // Extraer valores del formulario según el tipo
    if (tipoNuevo === 'PROBABILISTICA') {
        // Obtener valores del formulario de edición individual
        const probabilidadInput = document.getElementById('editProbSalidaUnica');
        const posOrigenInput = document.getElementById('editPosOrigenSalidaUnica');
        const posDestinoInput = document.getElementById('editPosDestinoSalidaUnica');

        if (!probabilidadInput || !posOrigenInput || !posDestinoInput) {
            fluviNotify.error('streetConnection.errors.saveFailed');
            return;
        }

        const probabilidad = parseFloat(probabilidadInput.value) / 100;
        const posOrigenHumano = parseInt(posOrigenInput.value);
        const posDestinoHumano = parseInt(posDestinoInput.value);

        const origen = conexion.origen;
        const destino = conexion.destino;

        // Validaciones
        if (isNaN(probabilidad) || probabilidad < 0 || probabilidad > 1) {
            fluviNotify.error('streetConnection.errors.invalidProbability');
            probabilidadInput.classList.add('is-invalid');
            return;
        }

        if (isNaN(posOrigenHumano) || posOrigenHumano < 1 || posOrigenHumano > origen.tamano) {
            fluviNotify.error('streetConnection.errors.sourcePositionRange', {
                max: origen.tamano,
            });
            posOrigenInput.classList.add('is-invalid');
            return;
        }

        if (isNaN(posDestinoHumano) || posDestinoHumano < 1 || posDestinoHumano > destino.tamano) {
            fluviNotify.error('streetConnection.errors.destinationPositionRange', {
                max: destino.tamano,
            });
            posDestinoInput.classList.add('is-invalid');
            return;
        }

        // Convertir a índices de computadora
        const posOrigen = posOrigenHumano - 1;
        const posDestino = posDestinoHumano - 1;

        // Modificar directamente la conexión existente
        conexion.probabilidadTransferencia = probabilidad;
        conexion.posOrigen = posOrigen;
        conexion.posDestino = posDestino;

        console.log(`✅ Conexión probabilística actualizada: Carril ${conexion.carrilOrigen + 1} → Carril ${conexion.carrilDestino + 1} (${(probabilidad * 100).toFixed(0)}%)`);

    } else if (tipoNuevo === 'INCORPORACION') {
        const selectCarrilDestino = document.getElementById('editSelectCarrilDestinoIncorp');
        const inputPosInicial = document.getElementById('editInputPosInicial');

        const carrilDestino = parseInt(selectCarrilDestino.value);
        const posInicialHumano = parseInt(inputPosInicial.value);

        // Validaciones mejoradas
        if (isNaN(carrilDestino)) {
            fluviNotify.error('streetConnection.errors.selectDestinationLane');
            selectCarrilDestino.classList.add('is-invalid');
            return;
        }
        if (isNaN(posInicialHumano)) {
            fluviNotify.error('streetConnection.errors.initialPosition');
            inputPosInicial.classList.add('is-invalid');
            return;
        }
        if (carrilDestino < 0 || carrilDestino >= conexion.destino.carriles) {
            fluviNotify.error('streetConnection.errors.destinationLaneRange', {
                max: conexion.destino.carriles - 1,
            });
            selectCarrilDestino.classList.add('is-invalid');
            return;
        }
        // Validar que la posición sea mayor que 0 (contar desde 1)
        if (posInicialHumano < 1 || posInicialHumano > conexion.destino.tamano) {
            fluviNotify.error('streetConnection.errors.initialPositionRange', {
                max: conexion.destino.tamano,
            });
            inputPosInicial.classList.add('is-invalid');
            return;
        }

        // Convertir de índice humano (desde 1) a índice de computadora (desde 0)
        const posInicial = posInicialHumano - 1;

        // Modificar propiedades directamente
        conexion.tipo = window.TIPOS_CONEXION.INCORPORACION;
        conexion.carrilDestino = carrilDestino;
        conexion.posDestino = posInicial;
        conexion.probabilidadTransferencia = 1.0;

    } else if (tipoNuevo === 'LINEAL') {
        // Para conexión lineal, los carriles permanecen iguales
        conexion.tipo = window.TIPOS_CONEXION.LINEAL;
        conexion.probabilidadTransferencia = 1.0;
        conexion.posOrigen = salidaCarril(conexion.origen, conexion.carrilOrigen);
        conexion.posDestino = entradaCarril(conexion.destino, conexion.carrilDestino);
    }

    if (window.isConnectionDirectionCompatible?.(conexion) === false) {
        Object.assign(conexion, previous);
        fluviNotify.warning('streetConnection.errors.incompatibleEdit');
        return;
    }

    // Si cambió el carril origen, mover la conexión en conexionesSalida
    if (carrilOrigenAntiguo !== conexion.carrilOrigen) {
        const origen = conexion.origen;

        // Remover del carril antiguo
        if (origen.conexionesSalida && origen.conexionesSalida[carrilOrigenAntiguo]) {
            const idx = origen.conexionesSalida[carrilOrigenAntiguo].indexOf(conexion);
            if (idx !== -1) {
                origen.conexionesSalida[carrilOrigenAntiguo].splice(idx, 1);
            }
        }

        // Agregar al nuevo carril
        if (!origen.conexionesSalida[conexion.carrilOrigen]) {
            origen.conexionesSalida[conexion.carrilOrigen] = [];
        }
        origen.conexionesSalida[conexion.carrilOrigen].push(conexion);
    }

    // Reinicializar intersecciones
    if (window.inicializarIntersecciones) {
        window.inicializarIntersecciones();
    }
    if (window.construirMapaIntersecciones) {
        window.construirMapaIntersecciones();
    }

    // Actualizar vista
    actualizarListaConexiones(window.calleSeleccionada);
    if (window.renderizarCanvas) {
        window.renderizarCanvas();
    }

    // Cerrar modal correctamente
    const modalEditElement = document.getElementById('modalEditarConexion');
    // Remover el foco antes de cerrar para evitar errores de accesibilidad
    if (modalEditElement && document.activeElement && modalEditElement.contains(document.activeElement)) {
        document.activeElement.blur();
    }
    const modal = bootstrap.Modal.getInstance(modalEditElement);
    if (modal) modal.hide();

    // Limpiar los handlers globales
    const btnConfirmar = document.getElementById('btnConfirmarEditarConexion');
    const selectTipo = document.getElementById('editSelectTipoConexion');

    if (handlerConfirmarEdicion !== null) {
        btnConfirmar.removeEventListener('click', handlerConfirmarEdicion);
        handlerConfirmarEdicion = null;
    }

    if (handlerCambioTipo !== null) {
        selectTipo.removeEventListener('change', handlerCambioTipo);
        handlerCambioTipo = null;
    }

    console.log(`✏️ Conexión ${index} editada: ${conexion.origen.nombre}[${conexion.carrilOrigen}] → ${conexion.destino.nombre}[${conexion.carrilDestino}] (${tipoNuevo})`);
    fluviNotify.success('notifications.streetConnection.updated');
}

// Eliminar una conexión (aplica cambios inmediatamente)
function eliminarConexion(index) {
    if (!window.conexiones || index < 0 || index >= window.conexiones.length) {
        fluviNotify.error('streetConnection.list.notFound');
        return;
    }

    const conexion = window.conexiones[index];
    const confirmacion = confirm(tr('streetConnection.list.deleteConfirm', {
        source: conexion.origen.nombre,
        destination: conexion.destino.nombre,
    }));

    if (!confirmacion) return;

    // Eliminar de conexionesSalida de la calle origen
    if (conexion.origen.conexionesSalida && conexion.origen.conexionesSalida[conexion.carrilOrigen]) {
        const idx = conexion.origen.conexionesSalida[conexion.carrilOrigen].indexOf(conexion);
        if (idx !== -1) {
            conexion.origen.conexionesSalida[conexion.carrilOrigen].splice(idx, 1);
        }
    }

    // Remover de window.conexiones
    window.conexiones.splice(index, 1);

    // Reinicializar intersecciones
    if (window.inicializarIntersecciones) {
        window.inicializarIntersecciones();
    }
    if (window.construirMapaIntersecciones) {
        window.construirMapaIntersecciones();
    }

    // Actualizar vista
    actualizarListaConexiones(window.calleSeleccionada);
    if (window.renderizarCanvas) {
        window.renderizarCanvas();
    }

    // Actualizar en PixiJS si está activo
    if (window.USE_PIXI && window.pixiApp && window.pixiApp.sceneManager) {
        // Limpiar y re-renderizar todas las conexiones
        window.pixiApp.sceneManager.conexionRenderer?.clearAll();
        if (window.conexiones && window.mostrarConexiones) {
            window.pixiApp.sceneManager.conexionRenderer?.renderAll(window.conexiones);
        }
    }

    console.log(`🗑️ Conexión ${index} eliminada de la simulación`);
    fluviNotify.success('notifications.streetConnection.deleted');
}


// ==================== EXPONER FUNCIONES GLOBALMENTE ====================

window.inicializarConstructor = inicializarConstructor;
window.agregarCalle = agregarCalle;
window.guardarSimulacion = guardarSimulacion;
window.cargarSimulacion = cargarSimulacion;
window.nuevaSimulacion = nuevaSimulacion;
window.simulacionActual = simulacionActual;

// Exponer funciones de gestión de conexiones
window.toggleListaConexiones = toggleListaConexiones;
window.actualizarListaConexiones = actualizarListaConexiones;
window.editarConexion = editarConexion;
window.eliminarConexion = eliminarConexion;

// Atajo Ctrl+S / Cmd+S: ejecuta la misma acción que "Guardar Simulación".
// preventDefault evita que el navegador abra su propio diálogo de guardar página.
document.addEventListener('keydown', event => {
    if (event.repeat || !(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
    if (String(event.key).toLowerCase() !== 's') return;
    event.preventDefault();
    guardarSimulacion();
});

// Inicializar cuando el DOM esté listo
if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', inicializarConstructor);
} else {
    // Si ya se cargó, inicializar directamente
    setTimeout(inicializarConstructor, 500);
}

console.log("🏗️ Constructor.js cargado");
