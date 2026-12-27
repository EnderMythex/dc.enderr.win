//! Ticket system: a panel to open private channels with the staff, with
//! claim, close and a transcript sent to the log channel.

use dc_core::guild::{DEFAULT_PRIORITY, GuildConfig, TICKET_PRIORITIES};
use serde_json::{Value, json};

use crate::{
    app::{roles_of, str_of},
    db::{self, Ticket},
    interactions::Ctx,
    lang::Lang,
    ui::{self, Msg},
};

const VIEW_CHANNEL: u64 = 1 << 10;
const SEND_MESSAGES: u64 = 1 << 11;
const EMBED_LINKS: u64 = 1 << 14;
const ATTACH_FILES: u64 = 1 << 15;
const READ_HISTORY: u64 = 1 << 16;
const MANAGE_CHANNELS: u64 = 1 << 4;
const PARTICIPANT: u64 = VIEW_CHANNEL | SEND_MESSAGES | EMBED_LINKS | ATTACH_FILES | READ_HISTORY;

/// Messages kept in a transcript (10 pages of 100).
const TRANSCRIPT_PAGES: usize = 10;

/// The panel posted in the ticket channel, in separate blocks: the
/// picture (when one is set), the title and text, then the way to open a
/// ticket.
pub fn panel(config: &GuildConfig) -> Msg {
    let tickets = &config.tickets;
    let color = tickets.look.color_or(ui::WHITE);
    let opener = if tickets.topics.is_empty() {
        ui::section_button(
            "**Need assistance?**\n-# A private channel with the staff opens for you.",
            ui::button(ui::STYLE_SUCCESS, "Open a ticket", "ticket:open"),
        )
    } else {
        ui::text(
            "**Need assistance?**\n-# Pick a topic: a private channel with the staff opens for you.",
        )
    };
    let mut blocks = vec![opener];
    if !tickets.topics.is_empty() {
        blocks.push(ui::row(vec![ui::select(
            "ticket:topic",
            "Choose a topic to open a ticket",
            &tickets.topics,
        )]));
    }
    // With a banner, the banner (title drawn on the bot's card background)
    // is a block of its own, the text the next one.
    let mut msg = if tickets.look.banner {
        let mut msg = ui::panel_card(&tickets.look, &tickets.title, Vec::new());
        msg.components
            .push(ui::container(color, vec![ui::text(tickets.text.clone())]));
        msg
    } else {
        ui::panel_card(
            &tickets.look,
            &tickets.title,
            vec![ui::text(tickets.text.clone())],
        )
    };
    msg.components.push(ui::container(color, blocks));
    if !tickets.panel_image.is_empty() {
        msg = msg.prepend(ui::container(
            color,
            vec![ui::gallery(&tickets.panel_image)],
        ));
    }
    if tickets.look.hide_bar {
        msg = msg.without_bar();
    }
    msg
}

/// The priority at this index, or Normal.
fn priority(index: i64) -> (&'static str, &'static str, &'static str, u32) {
    usize::try_from(index)
        .ok()
        .and_then(|index| TICKET_PRIORITIES.get(index))
        .copied()
        .unwrap_or(TICKET_PRIORITIES[DEFAULT_PRIORITY])
}

/// The first message of a ticket: number, topic, greeting, the answers of
/// the form, who handles it, its priority, and the buttons. Drawn again
/// when it is claimed or its priority changes.
pub fn intro(config: &GuildConfig, ticket: &Ticket) -> Msg {
    let tickets = &config.tickets;
    let lang = form_lang(config, &ticket.topic);
    let (emoji, english, french, priority_color) = priority(ticket.priority);
    let color = if tickets.priority {
        priority_color
    } else {
        tickets.look.color_or(ui::WHITE)
    };
    let mut blocks = Vec::new();
    if !tickets.image.is_empty() && !tickets.intro_banner {
        blocks.push(ui::gallery(&tickets.image));
    }
    let title = if ticket.topic.is_empty() {
        lang.pick("Nouveau ticket", "New ticket").to_owned()
    } else {
        ui::escape(&ticket.topic)
    };
    let user = format!("<@{}>", ticket.user_id);
    let greeting = if tickets.greeting.trim().is_empty() {
        if ticket.answers.is_empty() {
            lang.pick(
                "Salut {user} ! Décris ta demande ici, l'équipe te répondra dès que possible.",
                "Hello {user}! Describe your request here; the staff will answer as soon as possible.",
            )
        } else {
            lang.pick(
                "Salut {user} ! Merci, l'équipe te répondra ici dès que possible.",
                "Hello {user}! Thanks, the staff will answer here as soon as possible.",
            )
        }
        .to_owned()
    } else {
        tickets.greeting.clone()
    };
    let number = format!("{}{:04}", lang.pick("TICKET N°", "TICKET #"), ticket.number);
    let header = format!("-# {number}\n## {title}");
    let greeting = greeting.replace("{user}", &user);
    if tickets.intro_banner {
        blocks.push(ui::text(greeting));
    } else {
        blocks.push(ui::text(format!("{header}\n{greeting}")));
    }
    if !ticket.answers.is_empty() {
        blocks.push(ui::separator());
        blocks.push(ui::text(ui::truncate(&ticket.answers, 3000)));
    }
    blocks.push(ui::separator());
    let status = match &ticket.claimed_by {
        Some(staff) => format!(
            "✅ **{} <@{staff}>**",
            lang.pick("Pris en charge par", "Handled by")
        ),
        None => format!(
            "⏳ **{}**",
            lang.pick(
                "En attente d'un membre du staff",
                "Waiting for a staff member"
            )
        ),
    };
    let mut details = Vec::new();
    if tickets.priority {
        details.push(format!("{emoji} {}", lang.pick(french, english)));
    }
    details.push(format!(
        "🕒 {} <t:{}:R>",
        lang.pick("ouvert", "opened"),
        ticket.opened_at
    ));
    blocks.push(ui::text(format!("{status}\n-# {}", details.join(" · "))));
    let mut buttons = vec![ui::emoji_button(
        ui::STYLE_DANGER,
        "🔒",
        lang.pick("Fermer", "Close"),
        "ticket:close",
    )];
    if ticket.claimed_by.is_none() {
        buttons.push(ui::emoji_button(
            ui::STYLE_SUCCESS,
            "🙋",
            lang.pick("Prendre en charge", "Claim"),
            "ticket:claim",
        ));
    }
    blocks.push(ui::row(buttons));
    if tickets.priority {
        blocks.push(ui::row(vec![priority_select(lang, ticket.priority)]));
    }
    let msg = if tickets.intro_banner {
        // Drawn by the bot, like the welcome cards and the panel banners.
        let subtitle = if tickets.priority {
            format!(
                "{} {}",
                lang.pick("Importance :", "Priority:"),
                lang.pick(french, english)
            )
        } else {
            String::new()
        };
        let title = if ticket.topic.is_empty() {
            lang.pick("Nouveau ticket", "New ticket").to_owned()
        } else {
            ticket.topic.clone()
        };
        let svg = dc_core::cards::hero(&number, &title, &subtitle, color);
        Msg::with_image(color, "ticket.png", svg, blocks, vec![ui::text(header)])
    } else {
        Msg::card(color, blocks)
    };
    if tickets.look.hide_bar {
        msg.without_bar()
    } else {
        msg
    }
}

/// The menu to change the priority of a ticket.
fn priority_select(lang: Lang, current: i64) -> Value {
    let current = priority(current).1;
    let options: Vec<Value> = TICKET_PRIORITIES
        .iter()
        .enumerate()
        .map(|(index, (emoji, english, french, _))| {
            json!({
                "label": lang.pick(french, english),
                "value": index.to_string(),
                "emoji": { "name": emoji },
                "default": *english == current,
            })
        })
        .collect();
    json!({
        "type": 3,
        "custom_id": "ticket:priority",
        "placeholder": lang.pick("Importance du ticket", "Ticket priority"),
        "options": options,
        "min_values": 1,
        "max_values": 1,
    })
}

/// A priority picked in the menu of a ticket (by its member or the staff).
pub async fn set_priority(ctx: &Ctx) {
    let Some(mut ticket) = current(ctx).await else {
        return;
    };
    let config = ctx.config();
    if !config.tickets.priority {
        return ctx.defer_update().await;
    }
    if ticket.user_id != ctx.user_id() && !is_staff(ctx, &config) {
        let text = "Only the member who opened the ticket and the staff can change its priority.";
        return ctx
            .reply(Msg::notice(ui::RED, "Not allowed", text).ephemeral())
            .await;
    }
    let Some(index) = ctx.data["values"][0]
        .as_str()
        .and_then(|value| value.parse::<i64>().ok())
        .filter(|index| (0..TICKET_PRIORITIES.len() as i64).contains(index))
    else {
        return ctx.defer_update().await;
    };
    let changed = index != ticket.priority;
    ticket.priority = index;
    if let Err(error) = db::set_ticket_priority(&ctx.app.db, &ticket.channel_id, index).await {
        tracing::error!(%error, "saving a ticket priority failed");
    }
    ctx.update(intro(&config, &ticket)).await;
    if !changed {
        return;
    }
    let lang = form_lang(&config, &ticket.topic);
    let (emoji, english, french, color) = priority(index);
    let mut text = format!(
        "{emoji} {} **{}** {} <@{}>",
        lang.pick("Importance :", "Priority:"),
        lang.pick(french, english),
        lang.pick("par", "by"),
        ctx.user_id()
    );
    let mut msg = Msg::card(color, Vec::new());
    // Urgent: the staff is pinged.
    if index as usize == TICKET_PRIORITIES.len() - 1 && !config.tickets.staff_roles.is_empty() {
        let staff: Vec<String> = config
            .tickets
            .staff_roles
            .iter()
            .map(|r| format!("<@&{r}>"))
            .collect();
        text.push_str(&format!("\n-# {}", staff.join(" ")));
        msg.ping_roles = config.tickets.staff_roles.clone();
    }
    msg.components = vec![ui::container(color, vec![ui::text(text)])];
    if let Err(error) = ctx.app.api.send_message(&ticket.channel_id, &msg).await {
        tracing::debug!(%error, "announcing a ticket priority failed");
    }
}

/// Draws the first message of the ticket again (after a claim).
async fn redraw(ctx: &Ctx, config: &GuildConfig, ticket: &Ticket) {
    if ticket.message_id.is_empty() {
        return;
    }
    let msg = intro(config, ticket);
    if let Err(error) = ctx
        .app
        .api
        .edit_message(&ticket.channel_id, &ticket.message_id, &msg)
        .await
    {
        tracing::debug!(%error, "redrawing a ticket failed");
    }
}

fn is_staff(ctx: &Ctx, config: &GuildConfig) -> bool {
    let roles = roles_of(&ctx.member);
    config
        .tickets
        .staff_roles
        .iter()
        .any(|role| roles.contains(role))
        || ctx.is_admin()
}

pub const FORM_PREFIX: &str = "ticket:form:";

/// Is this channel an open ticket? Members write freely there (links,
/// invites, the scam message they report): the anti-scam, link lock and
/// flood checks leave it alone, so nobody is banned for reporting a scam.
pub async fn is_ticket_channel(app: &crate::app::App, channel: &str) -> bool {
    !channel.is_empty() && matches!(db::get_ticket(&app.db, channel).await, Ok(Some(_)))
}

/// May this member open a ticket? Answers them when not.
async fn may_open(ctx: &Ctx, config: &GuildConfig) -> bool {
    let tickets = &config.tickets;
    if !tickets.enabled {
        let text = "The ticket system is turned off.";
        ctx.reply(Msg::warning("Unavailable", text).ephemeral())
            .await;
        return false;
    }
    let open = db::open_tickets(&ctx.app.db, &ctx.guild_id, ctx.user_id())
        .await
        .unwrap_or_default();
    if open.len() >= tickets.max_open as usize {
        let list: Vec<String> = open.iter().map(|id| format!("<#{id}>")).collect();
        let text = format!("You already have an open ticket: {}", list.join(", "));
        ctx.reply(Msg::warning("Ticket already open", &text).ephemeral())
            .await;
        return false;
    }
    true
}

pub const HUMAN_PREFIX: &str = "ticket:human:";

/// Click on "Open a ticket", or a topic picked in the menu. A topic with a
/// link (a bug report) gets the link first, with a button to open the
/// ticket anyway.
pub async fn open(ctx: &Ctx) {
    let config = ctx.config();
    let index = ctx.data["values"][0]
        .as_str()
        .and_then(|index| index.parse::<usize>().ok());
    let topic = index
        .and_then(|index| config.tickets.topics.get(index))
        .cloned()
        .unwrap_or_default();
    if index.is_some() {
        reset_menu(ctx, &config);
    }
    if config.tickets.enabled
        && let (Some(index), Some(redirect)) = (index, config.tickets.redirect_for(&topic))
    {
        let msg = redirect_message(&config, &topic, index, redirect);
        return ctx.reply(msg).await;
    }
    open_topic(ctx, &config, index, topic).await;
}

/// Discord keeps the topic picked shown in the panel's menu, and picking
/// the same topic again then does nothing: the panel is posted again as it
/// is, which empties the menu.
fn reset_menu(ctx: &Ctx, config: &GuildConfig) {
    if ctx.message_id.is_empty() {
        return;
    }
    let app = ctx.app.clone();
    let (channel, message) = (ctx.channel_id.clone(), ctx.message_id.clone());
    let msg = panel(config);
    tokio::spawn(async move {
        // After the answer, so the form or the reply is not slowed down.
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        if let Err(error) = app.api.edit_message(&channel, &message, &msg).await {
            tracing::debug!(%error, "resetting the ticket menu failed");
        }
    });
}

/// "Human assistance" under a topic's link: the ticket opens as usual.
pub async fn human(ctx: &Ctx) {
    let config = ctx.config();
    let index = ctx
        .custom_id()
        .trim_start_matches(HUMAN_PREFIX)
        .parse::<usize>()
        .ok();
    let topic = index
        .and_then(|index| config.tickets.topics.get(index))
        .cloned()
        .unwrap_or_default();
    open_topic(ctx, &config, index, topic).await;
}

/// The link of a topic, privately, with a button to still open a ticket.
fn redirect_message(
    config: &GuildConfig,
    topic: &str,
    index: usize,
    redirect: &dc_core::guild::TicketRedirect,
) -> Msg {
    let lang = form_lang(config, topic);
    let text = if redirect.text.trim().is_empty() {
        lang.pick(
            "Pour ce sujet, passe par cette page : {url}\nSi tu as besoin d'un membre de l'équipe, clique sur « Assistance humaine ».",
            "For this topic, please use this page: {url}\nIf you need a team member, click “Human assistance”.",
        )
        .to_owned()
    } else {
        redirect.text.clone()
    };
    let text = text.replace("{url}", &redirect.url);
    Msg::card(
        config.tickets.look.color_or(ui::BLUE),
        vec![
            ui::text(format!("### {}", ui::escape(topic))),
            ui::text(text),
            ui::row(vec![
                ui::link_button(lang.pick("Ouvrir la page", "Open the page"), &redirect.url),
                ui::button(
                    ui::STYLE_SECONDARY,
                    lang.pick("Assistance humaine", "Human assistance"),
                    &format!("{HUMAN_PREFIX}{index}"),
                ),
            ]),
        ],
    )
    .ephemeral()
}

async fn open_topic(ctx: &Ctx, config: &GuildConfig, index: Option<usize>, topic: String) {
    if !may_open(ctx, config).await {
        return;
    }
    if config.tickets.questions {
        let lang = form_lang(config, &topic);
        let questions = questions(lang, &topic);
        let fields: Vec<ui::Field> = questions
            .iter()
            .map(|q| ui::Field {
                id: q.id,
                label: q.label,
                placeholder: q.placeholder,
                max: q.max,
                paragraph: q.paragraph,
                required: q.required,
            })
            .collect();
        let title = if topic.is_empty() {
            lang.pick("Ouvrir un ticket", "Open a ticket").to_owned()
        } else {
            ui::truncate(&topic, 45)
        };
        let id = format!(
            "{FORM_PREFIX}{}",
            index.map_or("x".to_owned(), |i| i.to_string())
        );
        return ctx.modal(ui::form_modal(&id, &title, &fields)).await;
    }
    create(ctx, config, &topic, None).await;
}

/// The form of a ticket was sent.
pub async fn submitted(ctx: &Ctx) {
    let config = ctx.config();
    let index = ctx
        .custom_id()
        .trim_start_matches(FORM_PREFIX)
        .parse::<usize>()
        .ok();
    let topic = index
        .and_then(|index| config.tickets.topics.get(index))
        .cloned()
        .unwrap_or_default();
    if !may_open(ctx, &config).await {
        return;
    }
    let lang = form_lang(&config, &topic);
    let questions = questions(lang, &topic);
    let answers = answers_text(lang, &questions, |id| {
        crate::interactions::modal_value(&ctx.data, id).to_owned()
    });
    create(ctx, &config, &topic, Some(answers)).await;
}

// ---------------------------------------------------------------- questions

/// A question of the ticket form (five at most).
pub struct Question {
    pub id: &'static str,
    pub label: &'static str,
    pub placeholder: &'static str,
    pub paragraph: bool,
    pub required: bool,
    pub max: u32,
}

/// French for a text with accents or common French words; English
/// otherwise (topic names are too short for the AI's language detection).
fn looks_french(text: &str) -> bool {
    const WORDS: &[&str] = &[
        "le",
        "la",
        "les",
        "un",
        "une",
        "des",
        "de",
        "du",
        "avec",
        "pour",
        "sur",
        "aide",
        "autre",
        "signaler",
        "proposer",
        "partenariat",
        "demande",
        "ton",
        "ta",
        "tes",
        "besoin",
        "ouvre",
        "salon",
    ];
    let text = text.to_lowercase();
    text.contains(['é', 'è', 'ê', 'à', 'ç', 'ù', 'ô', 'î', 'û'])
        || text
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| WORDS.contains(&word))
}

/// Language of the form: the one of the topic (or of the panel's text).
fn form_lang(config: &GuildConfig, topic: &str) -> Lang {
    let text = if topic.is_empty() {
        &config.tickets.text
    } else {
        topic
    };
    if looks_french(text) {
        Lang::Fr
    } else {
        Lang::En
    }
}

fn is_idea(topic: &str) -> bool {
    [
        "feature",
        "fonctionnalit",
        "suggest",
        "idée",
        "idea",
        "propos",
    ]
    .iter()
    .any(|word| topic.contains(word))
}

/// Questions asked for a topic (ported from the Misty bot): a bug, an
/// idea, or a single general question.
pub fn questions(lang: Lang, topic: &str) -> Vec<Question> {
    let q = |id, label, placeholder, paragraph, required, max| Question {
        id,
        label,
        placeholder,
        paragraph,
        required,
        max,
    };
    let topic = topic.to_lowercase();
    if topic.contains("bug") {
        vec![
            q(
                "did",
                lang.pick("Ce que tu as fait", "What you did"),
                lang.pick("1. J'ouvre…\n2. Je clique sur…", "1. I open…\n2. I click…"),
                true,
                true,
                1000,
            ),
            q(
                "happened",
                lang.pick("Ce qui s'est passé", "What happened"),
                lang.pick(
                    "Tu pourras ajouter des captures dans le ticket.",
                    "You can add screenshots in the ticket.",
                ),
                true,
                true,
                1000,
            ),
            q(
                "expected",
                lang.pick("Ce que tu attendais", "What you expected"),
                "",
                true,
                true,
                500,
            ),
            q(
                "always",
                lang.pick("Ça arrive à chaque fois ?", "Does it happen every time?"),
                lang.pick("Oui / Non / Parfois", "Yes / No / Sometimes"),
                false,
                true,
                100,
            ),
            q(
                "crash",
                lang.pick("Code de crash (facultatif)", "Crash code (optional)"),
                "MR-XXXXXXX",
                false,
                false,
                40,
            ),
        ]
    } else if is_idea(&topic) {
        vec![
            q(
                "idea",
                lang.pick("L'idée", "The idea"),
                lang.pick("Pouvoir…", "Being able to…"),
                true,
                true,
                1000,
            ),
            q(
                "why",
                lang.pick("Pourquoi : ce que ça améliore", "Why: what it makes better"),
                "",
                true,
                true,
                1000,
            ),
            q(
                "how",
                lang.pick("Comment ça pourrait marcher", "How it could work"),
                lang.pick("Facultatif.", "Optional."),
                true,
                false,
                1000,
            ),
        ]
    } else {
        vec![q(
            "text",
            lang.pick("Explique ta demande", "Explain your request"),
            lang.pick("Que se passe-t-il ?", "What's going on?"),
            true,
            true,
            1500,
        )]
    }
}

/// The answers as the text posted in the ticket (empty ones left out).
pub fn answers_text(lang: Lang, questions: &[Question], answer: impl Fn(&str) -> String) -> String {
    let mut out = Vec::new();
    for question in questions {
        let text = answer(question.id);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let text = ui::truncate(text, 1000);
        if questions.len() == 1 {
            out.push(text);
        } else if question.id == "crash" {
            out.push(format!(
                "**{}** `{}`",
                lang.pick("Code de crash", "Crash code"),
                text.replace('`', "")
            ));
        } else {
            out.push(format!("**{}**\n{text}", question.label));
        }
    }
    out.join("\n\n")
}

/// Creates the ticket channel; `answers`: the form, posted in it.
async fn create(ctx: &Ctx, config: &GuildConfig, topic: &str, answers: Option<String>) {
    let tickets = &config.tickets;
    let topic = topic.to_owned();
    let db = &ctx.app.db;
    let user_id = ctx.user_id();
    ctx.defer(true).await;
    let number = match db::next_ticket_number(db, &ctx.guild_id).await {
        Ok(number) => number,
        Err(error) => {
            tracing::error!(%error, "numbering a ticket failed");
            return ctx
                .reply(Msg::error("The ticket could not be created."))
                .await;
        }
    };

    // Private channel: hidden from everyone but the member, the staff and the bot.
    let allow = PARTICIPANT.to_string();
    let mut overwrites = vec![
        json!({ "id": ctx.guild_id, "type": 0, "allow": "0", "deny": VIEW_CHANNEL.to_string() }),
        json!({ "id": user_id, "type": 1, "allow": allow, "deny": "0" }),
        json!({ "id": ctx.app.user_id(), "type": 1, "allow": (PARTICIPANT | MANAGE_CHANNELS).to_string(), "deny": "0" }),
    ];
    for role in &tickets.staff_roles {
        overwrites.push(json!({ "id": role, "type": 0, "allow": allow, "deny": "0" }));
    }
    let mut body = json!({
        "name": format!("ticket-{number:04}"),
        "type": 0,
        "topic": format!("Ticket #{number:04} opened by {}", str_of(&ctx.user, "username")),
        "permission_overwrites": overwrites,
    });
    if let Some(category) = &tickets.category {
        body["parent_id"] = json!(category);
    }
    let channel = match ctx
        .app
        .api
        .post(&format!("/guilds/{}/channels", ctx.guild_id), &body)
        .await
    {
        Ok(channel) => channel,
        Err(error) => {
            tracing::warn!(guild = %ctx.guild_id, %error, "creating a ticket channel failed");
            return ctx.reply(Msg::error(&error.user_message())).await;
        }
    };
    let channel_id = str_of(&channel, "id").to_owned();

    let ticket = Ticket {
        channel_id: channel_id.clone(),
        user_id: user_id.to_owned(),
        number,
        topic: topic.clone(),
        claimed_by: None,
        opened_at: dc_core::now(),
        priority: DEFAULT_PRIORITY as i64,
        answers: answers.unwrap_or_default(),
        message_id: String::new(),
    };
    if let Err(error) = db::insert_ticket(db, &ctx.guild_id, &ticket).await {
        tracing::error!(%error, "saving a ticket failed");
    }

    let staff: Vec<String> = tickets
        .staff_roles
        .iter()
        .map(|role| format!("<@&{role}>"))
        .collect();
    let mut first = intro(config, &ticket).ping(user_id);
    let mut mentions = format!("<@{user_id}>");
    if !staff.is_empty() {
        mentions.push(' ');
        mentions.push_str(&staff.join(" "));
        first.ping_roles = tickets.staff_roles.clone();
    }
    // The mentions above the card, so they notify (like a message's text).
    let first = first.prepend(ui::text(mentions));
    match ctx.app.api.send_message(&channel_id, &first).await {
        Ok(sent) => {
            let _ = db::set_ticket_message(db, &channel_id, str_of(&sent, "id")).await;
        }
        Err(error) => tracing::warn!(%error, "posting in a new ticket failed"),
    }

    let text = format!("Your ticket is ready: <#{channel_id}>");
    ctx.reply(Msg::success("Ticket opened", &text)).await;
}

/// Loads the ticket of the current channel, or answers that there is none.
async fn current(ctx: &Ctx) -> Option<Ticket> {
    match db::get_ticket(&ctx.app.db, &ctx.channel_id).await {
        Ok(Some(ticket)) => Some(ticket),
        _ => {
            ctx.reply(Msg::error("This channel is not an open ticket."))
                .await;
            None
        }
    }
}

pub async fn claim(ctx: &Ctx) {
    let Some(ticket) = current(ctx).await else {
        return;
    };
    if !is_staff(ctx, &ctx.config()) {
        let text = "Only the staff can claim a ticket.";
        return ctx
            .reply(Msg::notice(ui::RED, "Not allowed", text).ephemeral())
            .await;
    }
    match db::claim_ticket(&ctx.app.db, &ticket.channel_id, ctx.user_id()).await {
        Ok(true) => {
            let claimed = Ticket {
                claimed_by: Some(ctx.user_id().to_owned()),
                ..ticket.clone()
            };
            redraw(ctx, &ctx.config(), &claimed).await;
            let text = format!("<@{}> is taking care of this ticket.", ctx.user_id());
            ctx.reply(Msg::success("Ticket claimed", &text)).await;
        }
        _ => {
            let by = ticket
                .claimed_by
                .map_or("someone".to_owned(), |id| format!("<@{id}>"));
            let text = format!("This ticket is already handled by {by}.");
            ctx.reply(Msg::warning("Already claimed", &text).ephemeral())
                .await;
        }
    }
}

fn may_close(ctx: &Ctx, ticket: &Ticket) -> bool {
    ticket.user_id == ctx.user_id() || is_staff(ctx, &ctx.config())
}

/// Click on "Close": asks for confirmation.
pub async fn ask_close(ctx: &Ctx) {
    let Some(ticket) = current(ctx).await else {
        return;
    };
    if !may_close(ctx, &ticket) {
        return ctx.reply(Msg::denied()).await;
    }
    let msg = Msg::banner(
        dc_core::cards::Tone::Confirm,
        "Close this ticket?",
        "The channel will be deleted. A transcript is kept for the staff.",
        vec![ui::row(vec![
            ui::button(ui::STYLE_DANGER, "Close the ticket", "ticket:close:yes"),
            ui::button(ui::STYLE_SECONDARY, "Cancel", "ticket:close:no"),
        ])],
    );
    ctx.reply(msg).await;
}

pub async fn cancel_close(ctx: &Ctx) {
    ctx.update(Msg::notice(ui::GREY, "Cancelled", "The ticket stays open."))
        .await;
}

/// Confirmed: saves the transcript, then deletes the channel.
pub async fn close(ctx: &Ctx) {
    let Some(ticket) = current(ctx).await else {
        return;
    };
    if !may_close(ctx, &ticket) {
        return ctx.reply(Msg::denied()).await;
    }
    ctx.update(Msg::notice(ui::GREY, "Closing…", "Saving the transcript."))
        .await;

    let config = ctx.config();
    let api = &ctx.app.api;
    if let Some(log_channel) = &config.tickets.log_channel {
        let (transcript, count) = transcript(ctx, &ticket).await;
        let mut lines = vec![
            format!("**Opened by:** <@{}>", ticket.user_id),
            format!("**Closed by:** <@{}>", ctx.user_id()),
            format!("**Opened:** <t:{}:f>", ticket.opened_at),
            format!("**Messages:** {count}"),
        ];
        if !ticket.topic.is_empty() {
            lines.insert(0, format!("**Topic:** {}", ui::escape(&ticket.topic)));
        }
        if let Some(staff) = &ticket.claimed_by {
            lines.push(format!("**Handled by:** <@{staff}>"));
        }
        if config.tickets.priority {
            let (emoji, english, _, _) = priority(ticket.priority);
            lines.push(format!("**Priority:** {emoji} {english}"));
        }
        let file_name = format!("ticket-{:04}.txt", ticket.number);
        let msg = Msg::card(
            ui::WHITE,
            vec![
                ui::text(format!("### Ticket #{:04} closed", ticket.number)),
                ui::text(lines.join("\n")),
                ui::separator(),
                json!({ "type": 13, "file": { "url": format!("attachment://{file_name}") } }),
            ],
        )
        .file(&file_name, transcript.into_bytes());
        if let Err(error) = api.send_message(log_channel, &msg).await {
            tracing::warn!(guild = %ctx.guild_id, %error, "sending a transcript failed");
        }
    }

    let reason = format!("Ticket closed by {}", str_of(&ctx.user, "username"));
    match api
        .delete(&format!("/channels/{}", ticket.channel_id), Some(&reason))
        .await
    {
        Ok(_) => {
            let _ = db::delete_ticket(&ctx.app.db, &ticket.channel_id).await;
        }
        Err(error) => {
            tracing::warn!(guild = %ctx.guild_id, %error, "deleting a ticket channel failed");
            let msg = Msg::error(&error.user_message());
            let _ = api.send_message(&ticket.channel_id, &msg).await;
        }
    }
}

/// Text transcript of the ticket, oldest message first, and its length.
async fn transcript(ctx: &Ctx, ticket: &Ticket) -> (String, usize) {
    let mut messages: Vec<Value> = Vec::new();
    let mut before = String::new();
    for _ in 0..TRANSCRIPT_PAGES {
        let mut path = format!("/channels/{}/messages?limit=100", ticket.channel_id);
        if !before.is_empty() {
            path.push_str(&format!("&before={before}"));
        }
        let Ok(Value::Array(page)) = ctx.app.api.get(&path).await else {
            break;
        };
        let Some(last) = page.last() else { break };
        before = str_of(last, "id").to_owned();
        let full = page.len() == 100;
        messages.extend(page);
        if !full {
            break;
        }
    }
    messages.reverse();

    let mut out = format!("Ticket #{:04}\n", ticket.number);
    if !ticket.topic.is_empty() {
        out.push_str(&format!("Topic: {}\n", ticket.topic));
    }
    out.push('\n');
    let mut count = 0;
    for message in &messages {
        let line = transcript_line(message);
        if !line.is_empty() {
            out.push_str(&line);
            out.push('\n');
            count += 1;
        }
    }
    (out, count)
}

/// One message as `[date time] author: text`, with attachment links.
fn transcript_line(message: &Value) -> String {
    let content = str_of(message, "content");
    let attachments: Vec<&str> = message["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|attachment| attachment["url"].as_str())
        .collect();
    // The bot's own cards have no plain text: leave them out.
    if content.is_empty() && attachments.is_empty() {
        return String::new();
    }
    let time = str_of(message, "timestamp")
        .get(..19)
        .unwrap_or("")
        .replace('T', " ");
    let mut line = format!(
        "[{time}] {}: {content}",
        str_of(&message["author"], "username")
    );
    for url in attachments {
        line.push_str(&format!("\n    [attachment] {url}"));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticket_forms() {
        let bug = questions(Lang::Fr, "Signaler un bug");
        assert_eq!(bug.len(), 5);
        assert!(!bug[4].required);
        assert_eq!(questions(Lang::En, "Suggest a feature").len(), 3);
        assert_eq!(questions(Lang::En, "Other").len(), 1);
        for (topic, french) in [
            ("Signaler un bug", true),
            ("Aide avec le launcher", true),
            ("Report a bug", false),
            ("Launcher help", false),
            ("Suggest a feature", false),
        ] {
            assert_eq!(looks_french(topic), french, "{topic}");
        }
        // Discord limits: 45 characters per label, 100 per placeholder.
        for (lang, topic) in [
            (Lang::Fr, "bug"),
            (Lang::En, "bug"),
            (Lang::Fr, "idée"),
            (Lang::En, "idea"),
            (Lang::En, "x"),
        ] {
            for q in questions(lang, topic) {
                assert!(q.label.chars().count() <= 45 && q.placeholder.chars().count() <= 100);
            }
        }
        let text = answers_text(Lang::Fr, &bug, |id| match id {
            "did" => "Je lance".into(),
            "crash" => "MR-AB12CD3".into(),
            _ => String::new(),
        });
        assert_eq!(
            text,
            "**Ce que tu as fait**
Je lance

**Code de crash** `MR-AB12CD3`"
        );
        let single = questions(Lang::En, "Other");
        assert_eq!(answers_text(Lang::En, &single, |_| " Help ".into()), "Help");
    }

    #[test]
    fn panel_offers_button_or_topics() {
        let mut config = GuildConfig::default();
        assert!(panel(&config).payload().to_string().contains("ticket:open"));
        config.tickets.topics = vec!["Billing".into(), "Report".into()];
        let payload = panel(&config).payload().to_string();
        assert!(payload.contains("ticket:topic") && payload.contains("Billing"));
    }

    #[test]
    fn transcript_lines() {
        let message = json!({
            "content": "hello",
            "timestamp": "2026-11-11T10:12:33.123000+00:00",
            "author": { "username": "ender" },
            "attachments": [{ "url": "https://cdn.example/a.png" }]
        });
        assert_eq!(
            transcript_line(&message),
            "[2026-11-11 10:12:33] ender: hello\n    [attachment] https://cdn.example/a.png"
        );
        let card = json!({ "content": "", "author": { "username": "bot" }, "attachments": [] });
        assert_eq!(transcript_line(&card), "");
    }

    #[test]
    fn first_message() {
        let mut config = GuildConfig::default();
        let ticket = Ticket {
            channel_id: "c".into(),
            user_id: "1".into(),
            number: 20,
            topic: "Partnership".into(),
            claimed_by: None,
            opened_at: 0,
            priority: 3,
            answers: String::new(),
            message_id: String::new(),
        };
        let msg = intro(&config, &ticket);
        let card = &msg.components[0];
        assert_eq!(card["accent_color"], TICKET_PRIORITIES[3].3);
        let first = card["components"][0]["content"].as_str().unwrap();
        assert!(
            first.contains("TICKET #0020") && first.contains("Partnership"),
            "{first}"
        );
        // Drawn banner: the number and topic are on the picture.
        config.tickets.intro_banner = true;
        let msg = intro(&config, &ticket);
        let card = &msg.components[0];
        assert_eq!(card["components"][0]["type"], 12);
        assert!(
            !card["components"][1]["content"]
                .as_str()
                .unwrap()
                .contains("TICKET")
        );
        config.tickets.look.hide_bar = true;
        let msg = intro(&config, &ticket);
        assert!(msg.components[0].get("accent_color").is_none());
        // The panel, in separate blocks.
        config.tickets.look.hide_bar = false;
        config.tickets.look.banner = true;
        let panel = panel(&config);
        assert_eq!(panel.components.len(), 3);
        assert_eq!(panel.components[0]["components"][0]["type"], 12);
    }
}
