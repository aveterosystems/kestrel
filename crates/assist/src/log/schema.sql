-- Times are seconds since 1970, by the clock of the computer.
CREATE TABLE IF NOT EXISTS conversations (
    id TEXT PRIMARY KEY,
    project TEXT NOT NULL,
    began REAL NOT NULL
);

CREATE TABLE IF NOT EXISTS entries (
    id INTEGER PRIMARY KEY,
    conversation TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    -- "main", or what another agent beside it was started for.
    agent TEXT NOT NULL,
    -- start: an agent was started. name: which, given: with what choice, text: its instructions.
    -- message: what the agent was told.
    -- phase, model, thought, answer: what it said of itself, and in words.
    -- writing: it wrote what a tool is to be given. letters: how many so far.
    -- call: a tool worked. given and text: what it got and answered. pictures: how many it showed.
    -- search: its own search of the web.
    -- spent: the tokens so far, by model.
    -- end: an answer was over. failed: with an error, and text says which.
    -- note: what the user did, such as accepting the draft.
    kind TEXT NOT NULL,
    name TEXT,
    given TEXT,
    text TEXT,
    failed INTEGER NOT NULL DEFAULT 0,
    letters INTEGER,
    pictures INTEGER,
    began REAL NOT NULL,
    -- NULL for a call that never came to an end.
    ended REAL
);

CREATE INDEX IF NOT EXISTS entries_by_conversation ON entries (conversation, began);

-- What happened, in order. silence: for how long nothing had been going on before it.
CREATE VIEW IF NOT EXISTS timeline AS
SELECT
    conversation,
    id,
    strftime('%Y-%m-%d %H:%M:%S', began, 'unixepoch', 'localtime') AS at,
    round(max(0, began - max(coalesce(ended, began)) OVER (
        PARTITION BY conversation ORDER BY began, id ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING
    )), 1) AS silence,
    round(ended - began, 1) AS seconds,
    agent,
    kind,
    name,
    failed,
    letters,
    substr(coalesce(text, ''), 1, 200) AS text
FROM entries
ORDER BY conversation, began, id;

-- What each tool took and how often it was refused, in each conversation.
CREATE VIEW IF NOT EXISTS tools AS
SELECT
    conversation,
    name,
    count(*) AS calls,
    sum(failed) AS failed,
    sum(ended IS NULL) AS unfinished,
    round(sum(ended - began), 1) AS seconds,
    round(max(ended - began), 1) AS longest,
    sum(length(given)) AS given,
    sum(length(text)) AS answered
FROM entries
WHERE kind = 'call'
GROUP BY conversation, name;
