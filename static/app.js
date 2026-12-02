(() => {
  "use strict";

  const TYPE_LABELS = {
    fill_blank: "Completar oración",
    order_words: "Ordenar palabras",
    order_sentences: "Ordenar párrafo",
    match_pairs: "Juntar pares",
  };

  const DEFAULT_PROMPTS = {
    fill_blank: "Completa los espacios faltantes en la oración.",
    order_words: "Ordena las palabras para construir la oración correcta.",
    order_sentences: "Ordena las oraciones para formar un párrafo coherente.",
    match_pairs: "Une cada elemento de la izquierda con su par de la derecha.",
  };

  // Global application state
  const state = {
    session: null,
    currentIndex: 0,
    score: 0,
    answered: 0,
    missedCount: 0,
    checkedCurrent: false,
    resultsByType: {},
    activeController: null,
  };

  // DOM helpers
  const $ = (id) => document.getElementById(id);

  const views = {
    upload: $("view-upload"),
    play: $("view-play"),
    summary: $("view-summary"),
  };

  const dom = {
    btnChangeFile: $("btn-change-file"),
    btnTheme: $("btn-theme"),
    themeIcon: $("theme-icon"),
    dropzone: $("dropzone"),
    fileInput: $("file-input"),
    optShuffle: $("opt-shuffle"),
    uploadError: $("upload-error"),
    uploadErrorTitle: $("upload-error-title"),
    uploadErrorList: $("upload-error-list"),

    packTitle: $("pack-title"),
    packDesc: $("pack-desc"),
    progressLabel: $("progress-label"),
    scoreLabel: $("score-label"),
    progressFill: $("progress-fill"),
    exerciseBadge: $("exercise-badge"),
    btnHint: $("btn-hint"),
    exercisePrompt: $("exercise-prompt"),
    exerciseHint: $("exercise-hint"),
    gameStage: $("game-stage"),
    feedbackBox: $("feedback-box"),
    feedbackTitle: $("feedback-title"),
    feedbackBody: $("feedback-body"),
    feedbackExplanation: $("feedback-explanation"),
    btnResetExercise: $("btn-reset-exercise"),
    btnCheck: $("btn-check"),
    btnNext: $("btn-next"),

    summaryTitle: $("summary-title"),
    summaryPercent: $("summary-percent"),
    summaryFraction: $("summary-fraction"),
    summaryBreakdown: $("summary-breakdown"),
    btnRetryMissed: $("btn-retry-missed"),
    btnRestartAll: $("btn-restart-all"),
    btnLoadAnother: $("btn-load-another"),
  };

  // -------------------------------------------------------------------------
  // Theme Management
  // -------------------------------------------------------------------------
  function initTheme() {
    const saved = localStorage.getItem("lexi-theme");
    const prefersDark =
      window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
    const theme = saved || (prefersDark ? "dark" : "light");
    applyTheme(theme);

    dom.btnTheme.addEventListener("click", () => {
      const current = document.documentElement.dataset.theme === "dark" ? "dark" : "light";
      const next = current === "dark" ? "light" : "dark";
      localStorage.setItem("lexi-theme", next);
      applyTheme(next);
    });
  }

  function applyTheme(theme) {
    document.documentElement.dataset.theme = theme;
    dom.themeIcon.textContent = theme === "dark" ? "☀" : "☾";
  }

  // -------------------------------------------------------------------------
  // View Switching
  // -------------------------------------------------------------------------
  function showView(name) {
    for (const [key, el] of Object.entries(views)) {
      el.classList.toggle("hidden", key !== name);
    }
    dom.btnChangeFile.classList.toggle("hidden", name === "upload");
  }

  function clearUploadError() {
    dom.uploadError.classList.add("hidden");
    dom.uploadErrorTitle.textContent = "";
    dom.uploadErrorList.innerHTML = "";
  }

  function showUploadError(title, details = []) {
    dom.uploadErrorTitle.textContent = title;
    dom.uploadErrorList.innerHTML = "";
    for (const item of details) {
      const li = document.createElement("li");
      li.textContent = item;
      dom.uploadErrorList.appendChild(li);
    }
    dom.uploadError.classList.remove("hidden");
  }

  // -------------------------------------------------------------------------
  // Extensible Game Renderers Registry
  // Each renderer returns { readAnswer(), canSubmit(), reset?(), showFeedback(detail), lock() }
  // -------------------------------------------------------------------------
  const GAME_RENDERERS = {
    fill_blank(exercise, stageEl, onChange) {
      const { segments, blank_count, choices } = exercise.payload;
      const inputs = [];
      let activeIndex = 0;

      const sentenceEl = document.createElement("div");
      sentenceEl.className = "fb-sentence";

      for (let i = 0; i < segments.length; i++) {
        if (segments[i]) {
          sentenceEl.appendChild(document.createTextNode(segments[i]));
        }
        if (i < blank_count) {
          const input = document.createElement("input");
          input.type = "text";
          input.className = "fb-input";
          input.autocomplete = "off";
          input.spellcheck = false;
          input.setAttribute("aria-label", `Espacio ${i + 1}`);
          input.addEventListener("focus", () => {
            activeIndex = i;
          });
          input.addEventListener("input", () => {
            const len = Math.max(8, input.value.length + 3);
            input.style.width = `${Math.min(28, len)}ch`;
            onChange();
          });
          input.addEventListener("keydown", (e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              handlePrimaryAction();
            }
          });
          inputs.push(input);
          sentenceEl.appendChild(input);
        }
      }

      stageEl.appendChild(sentenceEl);

      const choiceButtons = [];
      if (choices && choices.length > 0) {
        const bank = document.createElement("div");
        bank.className = "fb-choices";
        for (const word of choices) {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "chip";
          btn.textContent = word;
          btn.addEventListener("click", () => {
            if (state.checkedCurrent) return;
            // Pick active blank, or first empty blank if active is already filled
            let targetIdx = activeIndex;
            if (inputs[targetIdx] && inputs[targetIdx].value.trim() !== "") {
              const emptyIdx = inputs.findIndex((el) => el.value.trim() === "");
              if (emptyIdx !== -1) targetIdx = emptyIdx;
            }
            const target = inputs[targetIdx];
            if (!target) return;
            target.value = word;
            target.style.width = `${Math.min(28, Math.max(8, word.length + 3))}ch`;
            const nextEmpty = inputs.findIndex((el, idx) => idx > targetIdx && el.value.trim() === "");
            if (nextEmpty !== -1) {
              activeIndex = nextEmpty;
              inputs[nextEmpty].focus();
            }
            onChange();
          });
          choiceButtons.push(btn);
          bank.appendChild(btn);
        }
        stageEl.appendChild(bank);
      }

      if (inputs[0]) {
        setTimeout(() => inputs[0].focus(), 30);
      }

      return {
        hasReset: true,
        canSubmit: () => inputs.every((el) => el.value.trim().length > 0),
        readAnswer: () => ({
          type: "fill_blank",
          values: inputs.map((el) => el.value),
        }),
        reset: () => {
          for (const input of inputs) {
            input.value = "";
            input.style.width = "";
          }
          activeIndex = 0;
          if (inputs[0]) inputs[0].focus();
          onChange();
        },
        lock: () => {
          inputs.forEach((el) => (el.disabled = true));
          choiceButtons.forEach((b) => (b.disabled = true));
        },
        showFeedback: (detail) => {
          detail.blank_results.forEach((ok, idx) => {
            if (inputs[idx]) {
              inputs[idx].classList.add(ok ? "is-correct" : "is-wrong");
            }
          });
          if (detail.blank_results.every(Boolean)) {
            return null;
          }
          const wrap = document.createElement("div");
          const label = document.createElement("span");
          label.textContent = "Respuesta esperada: ";
          const strong = document.createElement("strong");
          strong.textContent = detail.expected.join(" · ");
          wrap.append(label, strong);
          return wrap;
        },
      };
    },

    order_words(exercise, stageEl, onChange) {
      const { tokens, context } = exercise.payload;
      let trayIndices = [];
      let draggedTrayPos = null;
      let locked = false;

      if (context) {
        const ctx = document.createElement("p");
        ctx.className = "context-line";
        ctx.textContent = context;
        stageEl.appendChild(ctx);
      }

      const trayEl = document.createElement("div");
      trayEl.className = "word-tray";

      const bankEl = document.createElement("div");
      bankEl.className = "word-bank";

      stageEl.append(trayEl, bankEl);

      function render() {
        trayEl.innerHTML = "";
        bankEl.innerHTML = "";

        if (trayIndices.length === 0) {
          const ph = document.createElement("span");
          ph.className = "word-tray-placeholder";
          ph.textContent = "Haz clic en las palabras de abajo para armar la oración…";
          trayEl.appendChild(ph);
        } else {
          trayIndices.forEach((tokenIdx, pos) => {
            const chip = document.createElement("button");
            chip.type = "button";
            chip.className = "chip is-in-tray";
            chip.textContent = tokens[tokenIdx];
            chip.disabled = locked;
            chip.draggable = !locked;

            chip.addEventListener("click", () => {
              if (locked) return;
              trayIndices.splice(pos, 1);
              render();
              onChange();
            });

            chip.addEventListener("dragstart", () => {
              draggedTrayPos = pos;
              chip.classList.add("is-dragging");
            });
            chip.addEventListener("dragend", () => {
              draggedTrayPos = null;
              chip.classList.remove("is-dragging");
            });
            chip.addEventListener("dragover", (e) => {
              e.preventDefault();
            });
            chip.addEventListener("drop", (e) => {
              e.preventDefault();
              if (locked || draggedTrayPos === null || draggedTrayPos === pos) return;
              const [moved] = trayIndices.splice(draggedTrayPos, 1);
              trayIndices.splice(pos, 0, moved);
              draggedTrayPos = null;
              render();
              onChange();
            });

            trayEl.appendChild(chip);
          });
        }

        const usedSet = new Set(trayIndices);
        tokens.forEach((word, tokenIdx) => {
          const chip = document.createElement("button");
          chip.type = "button";
          chip.className = "chip";
          chip.textContent = word;
          if (usedSet.has(tokenIdx)) {
            chip.classList.add("is-used");
            chip.disabled = true;
          } else {
            chip.disabled = locked;
          }
          chip.addEventListener("click", () => {
            if (locked || usedSet.has(tokenIdx)) return;
            trayIndices.push(tokenIdx);
            render();
            onChange();
          });
          bankEl.appendChild(chip);
        });
      }

      render();

      return {
        hasReset: true,
        canSubmit: () => trayIndices.length > 0,
        readAnswer: () => ({
          type: "order_words",
          words: trayIndices.map((idx) => tokens[idx]),
        }),
        reset: () => {
          trayIndices = [];
          render();
          onChange();
        },
        lock: () => {
          locked = true;
          render();
        },
        showFeedback: (detail) => {
          const wrap = document.createElement("div");
          const label = document.createElement("span");
          label.textContent = "Oración correcta: ";
          const strong = document.createElement("strong");
          strong.textContent = detail.expected.join(" ");
          wrap.append(label, strong);
          return wrap;
        },
      };
    },

    order_sentences(exercise, stageEl, onChange) {
      const { items, context } = exercise.payload;
      let currentOrder = items.map((item) => ({ ...item }));
      let draggedIdx = null;
      let locked = false;
      let positionResults = null;

      if (context) {
        const ctx = document.createElement("p");
        ctx.className = "context-line";
        ctx.textContent = context;
        stageEl.appendChild(ctx);
      }

      const listEl = document.createElement("div");
      listEl.className = "sentence-list";
      stageEl.appendChild(listEl);

      function moveItem(from, to) {
        if (to < 0 || to >= currentOrder.length || from === to) return;
        const [item] = currentOrder.splice(from, 1);
        currentOrder.splice(to, 0, item);
        render();
        onChange();
      }

      function render() {
        listEl.innerHTML = "";
        currentOrder.forEach((item, idx) => {
          const card = document.createElement("div");
          card.className = "sentence-card";
          card.draggable = !locked;

          if (positionResults) {
            card.classList.add(positionResults[idx] ? "is-correct" : "is-wrong");
          }

          card.addEventListener("dragstart", () => {
            if (locked) return;
            draggedIdx = idx;
            card.classList.add("is-dragging");
          });
          card.addEventListener("dragend", () => {
            draggedIdx = null;
            card.classList.remove("is-dragging");
            listEl
              .querySelectorAll(".is-drag-target")
              .forEach((el) => el.classList.remove("is-drag-target"));
          });
          card.addEventListener("dragover", (e) => {
            if (locked) return;
            e.preventDefault();
            if (draggedIdx !== null && draggedIdx !== idx) {
              card.classList.add("is-drag-target");
            }
          });
          card.addEventListener("dragleave", () => {
            card.classList.remove("is-drag-target");
          });
          card.addEventListener("drop", (e) => {
            e.preventDefault();
            card.classList.remove("is-drag-target");
            if (locked || draggedIdx === null || draggedIdx === idx) return;
            moveItem(draggedIdx, idx);
            draggedIdx = null;
          });

          const handle = document.createElement("span");
          handle.className = "sentence-handle";
          handle.textContent = "⋮⋮";
          handle.setAttribute("aria-hidden", "true");

          const num = document.createElement("span");
          num.className = "sentence-num";
          num.textContent = String(idx + 1);

          const text = document.createElement("span");
          text.className = "sentence-text";
          text.textContent = item.text;

          const controls = document.createElement("div");
          controls.className = "sentence-controls";

          const btnUp = document.createElement("button");
          btnUp.type = "button";
          btnUp.className = "btn-move";
          btnUp.textContent = "↑";
          btnUp.setAttribute("aria-label", "Subir oración");
          btnUp.disabled = locked || idx === 0;
          btnUp.addEventListener("click", () => moveItem(idx, idx - 1));

          const btnDown = document.createElement("button");
          btnDown.type = "button";
          btnDown.className = "btn-move";
          btnDown.textContent = "↓";
          btnDown.setAttribute("aria-label", "Bajar oración");
          btnDown.disabled = locked || idx === currentOrder.length - 1;
          btnDown.addEventListener("click", () => moveItem(idx, idx + 1));

          controls.append(btnUp, btnDown);
          card.append(handle, num, text, controls);
          listEl.appendChild(card);
        });
      }

      render();

      return {
        hasReset: false,
        canSubmit: () => true,
        readAnswer: () => ({
          type: "order_sentences",
          ordered_ids: currentOrder.map((i) => i.id),
        }),
        lock: () => {
          locked = true;
          render();
        },
        showFeedback: (detail) => {
          positionResults = detail.position_results;
          render();
          if (detail.position_results.every(Boolean)) {
            return null;
          }
          const wrap = document.createElement("div");
          const heading = document.createElement("div");
          heading.textContent = "Orden correcto del párrafo:";
          const ol = document.createElement("ol");
          ol.className = "feedback-list";
          for (const sentence of detail.expected) {
            const li = document.createElement("li");
            li.textContent = sentence;
            ol.appendChild(li);
          }
          wrap.append(heading, ol);
          return wrap;
        },
      };
    },

    match_pairs(exercise, stageEl, onChange) {
      const { left, right } = exercise.payload;
      let selectedLeft = null;
      let selectedRight = null;
      // Pairs stored as { leftIndex, rightIndex }
      let pairs = [];
      let locked = false;
      let feedbackMap = null;

      const grid = document.createElement("div");
      grid.className = "pairs-grid";

      const leftCol = document.createElement("div");
      leftCol.className = "pairs-col";

      const rightCol = document.createElement("div");
      rightCol.className = "pairs-col";

      grid.append(leftCol, rightCol);
      stageEl.appendChild(grid);

      function findPairByLeft(idx) {
        return pairs.findIndex((p) => p.leftIndex === idx);
      }

      function findPairByRight(idx) {
        return pairs.findIndex((p) => p.rightIndex === idx);
      }

      function tryCommitPair() {
        if (selectedLeft === null || selectedRight === null) return;
        // Remove any previous pairing involving either side
        pairs = pairs.filter(
          (p) => p.leftIndex !== selectedLeft && p.rightIndex !== selectedRight
        );
        pairs.push({ leftIndex: selectedLeft, rightIndex: selectedRight });
        selectedLeft = null;
        selectedRight = null;
        onChange();
      }

      function render() {
        leftCol.innerHTML = "";
        rightCol.innerHTML = "";

        left.forEach((label, idx) => {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "pair-item";
          btn.disabled = locked;

          const pairPos = findPairByLeft(idx);
          if (selectedLeft === idx) btn.classList.add("is-selected");
          if (pairPos !== -1) btn.classList.add("is-paired");

          if (feedbackMap && pairPos !== -1) {
            const ok = feedbackMap.get(label);
            if (ok !== undefined) {
              btn.classList.add(ok ? "is-correct" : "is-wrong");
            }
          }

          const span = document.createElement("span");
          span.textContent = label;
          btn.appendChild(span);

          if (pairPos !== -1) {
            const tag = document.createElement("span");
            tag.className = "pair-tag";
            tag.textContent = String(pairPos + 1);
            btn.appendChild(tag);
          }

          btn.addEventListener("click", () => {
            if (locked) return;
            if (pairPos !== -1 && selectedRight === null) {
              pairs.splice(pairPos, 1);
              selectedLeft = null;
              render();
              onChange();
              return;
            }
            selectedLeft = selectedLeft === idx ? null : idx;
            tryCommitPair();
            render();
          });

          leftCol.appendChild(btn);
        });

        right.forEach((label, idx) => {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "pair-item";
          btn.disabled = locked;

          const pairPos = findPairByRight(idx);
          if (selectedRight === idx) btn.classList.add("is-selected");
          if (pairPos !== -1) btn.classList.add("is-paired");

          if (feedbackMap && pairPos !== -1) {
            const pairedLeft = left[pairs[pairPos].leftIndex];
            const ok = feedbackMap.get(pairedLeft);
            if (ok !== undefined) {
              btn.classList.add(ok ? "is-correct" : "is-wrong");
            }
          }

          const span = document.createElement("span");
          span.textContent = label;
          btn.appendChild(span);

          if (pairPos !== -1) {
            const tag = document.createElement("span");
            tag.className = "pair-tag";
            tag.textContent = String(pairPos + 1);
            btn.appendChild(tag);
          }

          btn.addEventListener("click", () => {
            if (locked) return;
            if (pairPos !== -1 && selectedLeft === null) {
              pairs.splice(pairPos, 1);
              selectedRight = null;
              render();
              onChange();
              return;
            }
            selectedRight = selectedRight === idx ? null : idx;
            tryCommitPair();
            render();
          });

          rightCol.appendChild(btn);
        });
      }

      render();

      return {
        hasReset: true,
        canSubmit: () => pairs.length === left.length,
        readAnswer: () => ({
          type: "match_pairs",
          pairs: pairs.map((p) => ({
            left: left[p.leftIndex],
            right: right[p.rightIndex],
          })),
        }),
        reset: () => {
          pairs = [];
          selectedLeft = null;
          selectedRight = null;
          render();
          onChange();
        },
        lock: () => {
          locked = true;
          render();
        },
        showFeedback: (detail) => {
          feedbackMap = new Map();
          for (const item of detail.pair_results) {
            feedbackMap.set(item.left, item.correct);
          }
          render();
          if (detail.pair_results.every((r) => r.correct)) {
            return null;
          }
          const wrap = document.createElement("div");
          const heading = document.createElement("div");
          heading.textContent = "Pares correctos:";
          const ul = document.createElement("ul");
          ul.className = "feedback-list";
          for (const pair of detail.expected) {
            const li = document.createElement("li");
            li.textContent = `${pair.left} ↔ ${pair.right}`;
            ul.appendChild(li);
          }
          wrap.append(heading, ul);
          return wrap;
        },
      };
    },
  };

  // -------------------------------------------------------------------------
  // Session Flow
  // -------------------------------------------------------------------------
  function startSession(sessionData) {
    state.session = sessionData;
    state.currentIndex = 0;
    state.score = 0;
    state.answered = 0;
    state.missedCount = 0;
    state.checkedCurrent = false;
    state.resultsByType = {};

    dom.packTitle.textContent = sessionData.title;
    if (sessionData.description) {
      dom.packDesc.textContent = sessionData.description;
      dom.packDesc.classList.remove("hidden");
    } else {
      dom.packDesc.classList.add("hidden");
    }

    showView("play");
    renderCurrentExercise();
  }

  function renderCurrentExercise() {
    const { session, currentIndex } = state;
    const exercise = session.exercises[currentIndex];
    state.checkedCurrent = false;

    dom.progressLabel.textContent = `${currentIndex + 1} / ${session.total}`;
    dom.scoreLabel.textContent = `${state.score} ${state.score === 1 ? "acierto" : "aciertos"}`;
    dom.progressFill.style.width = `${(currentIndex / session.total) * 100}%`;

    dom.exerciseBadge.textContent = TYPE_LABELS[exercise.type] || exercise.type;
    dom.exercisePrompt.textContent =
      exercise.prompt || DEFAULT_PROMPTS[exercise.type] || "Completa el ejercicio.";

    dom.exerciseHint.classList.add("hidden");
    dom.exerciseHint.textContent = exercise.hint || "";
    dom.btnHint.classList.toggle("hidden", !exercise.hint);
    dom.btnHint.textContent = "Ver pista";

    dom.feedbackBox.classList.add("hidden");
    dom.feedbackBox.classList.remove("is-correct", "is-wrong");
    dom.feedbackBody.innerHTML = "";
    dom.feedbackExplanation.classList.add("hidden");

    dom.btnCheck.classList.remove("hidden");
    dom.btnNext.classList.add("hidden");
    dom.btnNext.textContent =
      currentIndex + 1 === session.total ? "Ver resumen →" : "Siguiente →";

    dom.gameStage.innerHTML = "";
    const renderer = GAME_RENDERERS[exercise.type];
    if (!renderer) {
      dom.gameStage.textContent = `Tipo de juego no soportado: ${exercise.type}`;
      dom.btnCheck.disabled = true;
      return;
    }

    const syncButtons = () => {
      if (!state.activeController) return;
      dom.btnCheck.disabled = !state.activeController.canSubmit();
    };

    state.activeController = renderer(exercise, dom.gameStage, syncButtons);
    dom.btnResetExercise.classList.toggle("hidden", !state.activeController.hasReset);
    dom.btnResetExercise.disabled = false;
    syncButtons();
  }

  async function submitCurrentAnswer() {
    if (state.checkedCurrent || !state.activeController) return;
    if (!state.activeController.canSubmit()) return;

    dom.btnCheck.disabled = true;
    const exercise = state.session.exercises[state.currentIndex];
    const answer = state.activeController.readAnswer();

    try {
      const resp = await fetch(`/api/sessions/${state.session.session_id}/check`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          exercise_index: exercise.index,
          answer,
        }),
      });
      const data = await resp.json();
      if (!resp.ok) {
        alert(data.error || "No se pudo evaluar la respuesta.");
        dom.btnCheck.disabled = false;
        return;
      }

      state.checkedCurrent = true;
      state.score = data.score;
      state.answered = data.answered;
      state.missedCount = data.missed_count;

      const bucket = state.resultsByType[exercise.type] || { correct: 0, total: 0 };
      bucket.total += 1;
      if (data.correct) bucket.correct += 1;
      state.resultsByType[exercise.type] = bucket;

      state.activeController.lock();
      dom.btnResetExercise.disabled = true;

      dom.scoreLabel.textContent = `${state.score} ${state.score === 1 ? "acierto" : "aciertos"}`;
      dom.progressFill.style.width = `${((state.currentIndex + 1) / state.session.total) * 100}%`;

      dom.feedbackBox.classList.remove("hidden", "is-correct", "is-wrong");
      dom.feedbackBox.classList.add(data.correct ? "is-correct" : "is-wrong");
      dom.feedbackTitle.textContent = data.correct ? "Correcto" : "Revisa tu respuesta";

      dom.feedbackBody.innerHTML = "";
      const detailNode = state.activeController.showFeedback(data.detail);
      if (detailNode) {
        dom.feedbackBody.appendChild(detailNode);
      }

      if (data.explanation) {
        dom.feedbackExplanation.textContent = data.explanation;
        dom.feedbackExplanation.classList.remove("hidden");
      } else {
        dom.feedbackExplanation.classList.add("hidden");
      }

      dom.btnCheck.classList.add("hidden");
      dom.btnNext.classList.remove("hidden");
      dom.btnNext.focus();
    } catch (err) {
      alert("Error de conexión con el servidor local.");
      dom.btnCheck.disabled = false;
    }
  }

  function advanceExercise() {
    if (state.currentIndex + 1 < state.session.total) {
      state.currentIndex += 1;
      renderCurrentExercise();
    } else {
      renderSummary();
    }
  }

  function handlePrimaryAction() {
    if (!state.session || views.play.classList.contains("hidden")) return;
    if (state.checkedCurrent) {
      advanceExercise();
    } else {
      submitCurrentAnswer();
    }
  }

  function renderSummary() {
    const { session, score, missedCount, resultsByType } = state;
    const pct = session.total > 0 ? Math.round((score / session.total) * 100) : 0;

    dom.summaryTitle.textContent = session.title;
    dom.summaryPercent.textContent = `${pct}%`;
    dom.summaryFraction.textContent = `${score} de ${session.total} ejercicios correctos`;

    dom.summaryBreakdown.innerHTML = "";
    for (const [type, stats] of Object.entries(resultsByType)) {
      const row = document.createElement("div");
      row.className = "breakdown-row";
      const label = document.createElement("span");
      label.textContent = TYPE_LABELS[type] || type;
      const val = document.createElement("strong");
      val.textContent = `${stats.correct} / ${stats.total}`;
      row.append(label, val);
      dom.summaryBreakdown.appendChild(row);
    }

    if (missedCount > 0) {
      dom.btnRetryMissed.textContent = `Repasar incorrectos (${missedCount})`;
      dom.btnRetryMissed.classList.remove("hidden");
    } else {
      dom.btnRetryMissed.classList.add("hidden");
    }

    showView("summary");
  }

  async function restartSession(mode) {
    if (!state.session) return;
    try {
      const resp = await fetch(`/api/sessions/${state.session.session_id}/restart`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          mode,
          shuffle_exercises: dom.optShuffle.checked ? true : null,
        }),
      });
      const data = await resp.json();
      if (!resp.ok) {
        alert(data.error || "No se pudo reiniciar la sesión.");
        return;
      }
      startSession(data);
    } catch {
      alert("Error de conexión al reiniciar la sesión.");
    }
  }

  // -------------------------------------------------------------------------
  // File Upload & Drag-and-Drop
  // -------------------------------------------------------------------------
  async function handleFile(file) {
    clearUploadError();
    if (!file) return;

    try {
      const content = await file.text();
      const resp = await fetch("/api/sessions", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          filename: file.name,
          content,
          shuffle_exercises: dom.optShuffle.checked ? true : null,
        }),
      });
      const data = await resp.json();
      if (!resp.ok) {
        showUploadError(data.error || "Error al cargar el archivo.", data.details || []);
        return;
      }
      startSession(data);
    } catch {
      showUploadError("No se pudo leer o enviar el archivo al servidor.");
    } finally {
      dom.fileInput.value = "";
    }
  }

  function initEvents() {
    dom.dropzone.addEventListener("click", () => dom.fileInput.click());
    dom.dropzone.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        dom.fileInput.click();
      }
    });

    dom.fileInput.addEventListener("change", (e) => {
      const file = e.target.files && e.target.files[0];
      if (file) handleFile(file);
    });

    ["dragenter", "dragover"].forEach((evt) => {
      dom.dropzone.addEventListener(evt, (e) => {
        e.preventDefault();
        dom.dropzone.classList.add("is-dragover");
      });
    });

    ["dragleave", "drop"].forEach((evt) => {
      dom.dropzone.addEventListener(evt, (e) => {
        e.preventDefault();
        dom.dropzone.classList.remove("is-dragover");
      });
    });

    dom.dropzone.addEventListener("drop", (e) => {
      const file = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
      if (file) handleFile(file);
    });

    dom.btnHint.addEventListener("click", () => {
      const isHidden = dom.exerciseHint.classList.toggle("hidden");
      dom.btnHint.textContent = isHidden ? "Ver pista" : "Ocultar pista";
    });

    dom.btnResetExercise.addEventListener("click", () => {
      if (state.activeController && state.activeController.reset && !state.checkedCurrent) {
        state.activeController.reset();
      }
    });

    dom.btnCheck.addEventListener("click", submitCurrentAnswer);
    dom.btnNext.addEventListener("click", advanceExercise);

    dom.btnRetryMissed.addEventListener("click", () => restartSession("missed"));
    dom.btnRestartAll.addEventListener("click", () => restartSession("all"));

    const goUpload = () => {
      clearUploadError();
      showView("upload");
    };
    dom.btnChangeFile.addEventListener("click", goUpload);
    dom.btnLoadAnother.addEventListener("click", goUpload);
  }

  initTheme();
  initEvents();
})();
