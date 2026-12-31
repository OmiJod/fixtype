// Two things to change at launch:
const SETTINGS = {
  /** Set to true once https://github.com/OmiJod/fixtype is public. */
  repoPublic: false,
  /** The code from GoatCounter: for "mycode.goatcounter.com" write "mycode". */
  goatcounter: "fixtype",
};
const REPO = "OmiJod/fixtype";

/** Prepared examples. "_word_" in a draft gets a squiggle. */
const CHATS = [
  {
    name: "Sam",
    messages: [["Sam", "Morning! Did you see the new plan?"], ["Sam", "Still on for the meeting today?"]],
    draft: "hey i _cant_ make the meeting at 3, can we do _tomorow_ _insted_",
    fixed: "Hey, I can't make the meeting at 3. Can we do tomorrow instead?",
    styles: {
      Professional: "I am unable to attend the meeting at 3. Could we reschedule it for tomorrow?",
      Casual: "Hey, I can't make it at 3. Can we do tomorrow instead?",
      Social: "Can't make 3 today! Tomorrow work for everyone? 🙌",
      Polite: "I'm sorry, but I can't make the meeting at 3. Would tomorrow suit you instead?",
    },
  },
  {
    name: "Priya",
    messages: [["Priya", "Hi! How is the report going?"], ["Priya", "No rush, just checking"]],
    draft: "_sory_ its taking longer _then_ i _thougt_, you will have it by friday",
    fixed: "Sorry, it's taking longer than I thought. You will have it by Friday.",
    styles: {
      Professional: "Apologies, this is taking longer than I expected. You will have it by Friday.",
      Casual: "Sorry, it's taking longer than I thought. You'll have it by Friday!",
      Social: "Taking a bit longer than I thought, sorry! It's yours by Friday 🙏",
      Polite: "I'm so sorry, this is taking longer than I thought. You will have it by Friday.",
    },
  },
  {
    name: "Weekend plans",
    messages: [["Alex", "Picnic on Saturday, who's coming?"], ["Jo", "Me! I'll bring drinks"]],
    draft: "im in! _dose_ anyone _no_ what time and _weather_ i _shoud_ bring food",
    fixed: "I'm in! Does anyone know what time and whether I should bring food?",
    styles: {
      Professional: "I will be there. Could someone confirm the time and whether I should bring food?",
      Casual: "I'm in! Anyone know what time, and should I bring food?",
      Social: "Count me in! 🎉 What time, and should I bring food?",
      Polite: "I'd love to come! Could someone please tell me what time, and whether I should bring food?",
    },
  },
];

const $ = (id) => document.getElementById(id);

function make(tag, props = {}, ...children) {
  const element = Object.assign(document.createElement(tag), props);
  element.append(...children);
  return element;
}

function startDemo() {
  const box = $("box");
  const mirror = $("mirror");
  const popup = $("popup");
  const loading = $("loading");
  const results = $("results");
  const field = box.parentElement;
  const choices = [...popup.querySelectorAll(".choice")];

  let chat = CHATS[0];
  let replaced = false;
  /** Counts rewrites and closes, so a late result can tell it is out of date. */
  let turn = 0;

  const isSelected = () => box.selectionStart !== box.selectionEnd;

  /** Says what to do next, with buttons that do it. */
  function coach(text, ...buttons) {
    if ($("coach-text").textContent !== text) $("coach-text").textContent = text;
    $("coach-buttons").replaceChildren(
      ...buttons.map(([label, onclick]) => make("button", { type: "button", textContent: label, onclick })),
    );
  }

  function coachSelection() {
    if (!popup.hidden) return;
    if (isSelected()) coach("Now press Ctrl+Alt+R, or use this button.", ["Open FixType", openPopup]);
    else if (replaced) coachReplaced();
    else coach("Select the message in the box.", ["Select it for me", selectAll]);
  }

  function coachReplaced() {
    coach(
      "Replaced. FixType never presses Enter, so sending is up to you.",
      ["Undo", undo],
      ["Try the next chat", nextChat],
    );
  }

  function nextChat() {
    openChat(CHATS[(CHATS.indexOf(chat) + 1) % CHATS.length]);
    box.focus();
  }

  function selectAll() {
    box.focus();
    box.setSelectionRange(0, box.value.length);
    coachSelection();
  }

  /** Shows a message. Words between underscores get a squiggle. */
  function setMessage(text) {
    const parts = text.split("_").map((part, i) => (i % 2 ? make("u", {}, part) : part));
    mirror.replaceChildren(make("span", {}, ...parts));
    box.value = mirror.textContent;
    box.setSelectionRange(box.value.length, box.value.length);
  }

  function openChat(next) {
    closePopup();
    chat = next;
    replaced = false;
    $("chat-name").textContent = chat.name;
    $("messages").replaceChildren(
      ...chat.messages.map(([who, text]) => make("li", {}, make("b", {}, who), text)),
    );
    for (const button of document.querySelectorAll(".chats button"))
      button.setAttribute("aria-pressed", `${button.textContent === chat.name}`);
    setMessage(chat.draft);
    coachSelection();
  }

  function openPopup() {
    if (!popup.hidden) return;
    if (!isSelected()) {
      box.focus();
      return coach("Select some text first.", ["Select it for me", selectAll]);
    }
    // The examples cover the whole message, so take all of it.
    box.setSelectionRange(0, box.value.length);
    field.classList.add("is-selected");
    for (const choice of choices) choice.setAttribute("aria-pressed", "false");
    results.hidden = loading.hidden = true;
    popup.hidden = false;
    coach("Choose Fix grammar for one corrected version, or Writing style for four.");
    choices[0].focus({ preventScroll: true });
    popup.scrollIntoView({ block: "nearest" });
  }

  function closePopup() {
    turn++;
    popup.hidden = true;
    field.classList.remove("is-selected");
  }

  function dismiss() {
    closePopup();
    box.focus();
    coachSelection();
  }

  function rewrite(choice) {
    const mine = ++turn;
    for (const each of choices) each.setAttribute("aria-pressed", `${each === choice}`);
    results.hidden = true;
    loading.hidden = false;
    coach("Rewriting…");
    setTimeout(() => {
      if (mine !== turn) return;
      const versions = choice.dataset.action === "fix" ? { Fixed: chat.fixed } : chat.styles;
      results.replaceChildren(...Object.entries(versions).map(([name, text]) => card(name, text)));
      loading.hidden = true;
      results.hidden = false;
      popup.scrollIntoView({ block: "nearest" });
      coach(
        choice.dataset.action === "fix"
          ? "Here is the corrected version. Press Replace to use it."
          : "Press Replace on the version you like.",
      );
    }, 800);
  }

  function card(name, text) {
    const copy = make("button", { type: "button", className: "quiet", textContent: "Copy" });
    copy.setAttribute("aria-label", `Copy ${name}`);
    copy.onclick = async () => {
      try {
        await navigator.clipboard.writeText(text);
        copy.textContent = "Copied";
      } catch {
        copy.textContent = "Couldn't copy";
      }
    };
    const replace = make("button", { type: "button", className: "primary", textContent: "Replace" });
    replace.setAttribute("aria-label", `Replace with ${name}`);
    replace.onclick = () => {
      closePopup();
      setMessage(text);
      replaced = true;
      box.focus();
      coachReplaced();
    };
    const actions = make("div", { className: "actions" }, copy, replace);
    return make("li", {}, make("h4", {}, name), make("p", {}, text), actions);
  }

  function undo() {
    replaced = false;
    setMessage(chat.draft);
    box.focus();
    coachSelection();
  }

  document.querySelector(".chats").append(
    ...CHATS.map((each) =>
      make("button", { type: "button", textContent: each.name, onclick: () => openChat(each) }),
    ),
  );
  for (const choice of choices) choice.onclick = () => rewrite(choice);
  $("close").onclick = dismiss;
  document.addEventListener("selectionchange", () => {
    if (document.activeElement === box) coachSelection();
  });
  box.addEventListener("select", coachSelection);
  document.addEventListener("keydown", (event) => {
    // On some keyboards Alt changes the letter, so check the key's position too.
    const isR = event.code === "KeyR" || event.key.toLowerCase() === "r";
    if (event.ctrlKey && event.altKey && isR) {
      event.preventDefault();
      if (!event.repeat) openPopup();
    } else if (event.key === "Escape" && !popup.hidden) {
      dismiss();
    } else if (event.key === "z" && (event.ctrlKey || event.metaKey) && replaced && event.target === box) {
      event.preventDefault();
      undo();
    }
  });
  // Holding Enter or Space must not press a button again and again.
  popup.addEventListener("keydown", (event) => {
    if (event.repeat && (event.key === "Enter" || event.key === " ")) event.preventDefault();
  });

  openChat(chat);
}

async function getJson(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url} answered ${response.status}`);
  return response.json();
}

/** Shows real numbers only. A number that can't be loaded stays hidden. */
export async function loadStats({ repoPublic, goatcounter }) {
  const section = $("stats");
  const show = (name, value) => {
    if (value === undefined || value === null || value === "") return;
    const place = section.querySelector(`[data-stat="${name}"]`);
    place.textContent = typeof value === "number" ? value.toLocaleString("en") : value;
    place.parentElement.hidden = false;
  };

  const jobs = [];
  if (repoPublic) {
    const api = `https://api.github.com/repos/${REPO}`;
    jobs.push(
      getJson(api).then((repo) => {
        show("stars", repo.stargazers_count);
        show("forks", repo.forks_count);
        const day = { day: "numeric", month: "short", year: "numeric" };
        if (repo.pushed_at) show("updated", new Date(repo.pushed_at).toLocaleDateString("en-GB", day));
      }),
      getJson(`${api}/releases?per_page=100`).then((releases) => {
        const files = releases.flatMap((release) => release.assets);
        if (files.length) show("downloads", files.reduce((sum, file) => sum + file.download_count, 0));
      }),
    );
  }
  if (goatcounter) {
    const site = `https://${goatcounter}.goatcounter.com`;
    $("counting").hidden = false;
    const script = make("script", { async: true, src: "https://gc.zgo.at/count.js" });
    script.dataset.goatcounter = `${site}/count`;
    document.head.append(script);
    jobs.push(getJson(`${site}/counter/TOTAL.json`).then((total) => show("visits", total.count)));
  }
  await Promise.allSettled(jobs);
  section.hidden = !section.querySelector("dl > div:not([hidden]), .todo");
}

startDemo();
void loadStats(SETTINGS);
