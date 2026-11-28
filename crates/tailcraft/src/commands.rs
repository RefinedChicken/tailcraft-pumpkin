//! `/tailcraft address` and `/tailcraft regenerate [confirm]`, for ops level 4
//! and the console.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use pumpkin::command::CommandContext;
use pumpkin::command::argument_builder::{ArgumentBuilder, command, literal};
use pumpkin::command::node::{CommandExecutor, CommandExecutorResult};
use pumpkin::net::DisconnectReason;
use pumpkin::plugin::Context;
use pumpkin_util::PermissionLvl;
use pumpkin_util::permission::{Permission, PermissionDefault};
use pumpkin_util::text::TextComponent;
use pumpkin_util::text::click::ClickEvent;
use pumpkin_util::text::color::NamedColor;
use tailcraft_host::{Host, is_tunnel_peer};

const DESCRIPTION: &str = "Show or regenerate the Tailcraft address";
/// Registered relative to the plugin; Pumpkin prefixes it with `tailcraft:`.
const PERMISSION: &str = "command.tailcraft";
const CONFIRM_COMMAND: &str = "/tailcraft regenerate confirm";
/// Time for the kick message to travel through the old tunnel before it closes.
const KICK_FLUSH: Duration = Duration::from_secs(1);

pub fn register(context: &Arc<Context>, host: Arc<Host>, target: SocketAddr) -> Result<(), String> {
    context.register_permission(Permission::new(
        &format!("tailcraft:{PERMISSION}"),
        DESCRIPTION,
        PermissionDefault::Op(PermissionLvl::Four),
    ))?;
    let regenerate = Regenerate { host: Arc::clone(&host), target, context: Arc::clone(context) };
    context.register_command(
        command("tailcraft", DESCRIPTION)
            .then(literal("address").executes(Address(host)))
            .then(
                literal("regenerate")
                    .executes(RegenerateWarning)
                    .then(literal("confirm").executes(regenerate)),
            ),
        PERMISSION,
    );
    Ok(())
}

struct Address(Arc<Host>);

impl CommandExecutor for Address {
    fn execute(&self, context: &CommandContext) -> CommandExecutorResult {
        let message = match self.0.address() {
            Some(address) => TextComponent::text(address.clone())
                .color_named(NamedColor::Aqua)
                .click_event(ClickEvent::CopyToClipboard { value: address.into() }),
            None => TextComponent::text("Tailcraft is not connected yet."),
        };
        context.source.send_feedback(message, false);
        Ok(1)
    }
}

/// `/tailcraft regenerate` on its own only explains what would happen.
struct RegenerateWarning;

impl CommandExecutor for RegenerateWarning {
    fn execute(&self, context: &CommandContext) -> CommandExecutorResult {
        let message = TextComponent::text(
            "This makes a new Tailcraft address. The old one stops working, and everyone connected through Tailcraft is disconnected. ",
        )
        .color_named(NamedColor::Gold)
        .add_child(
            TextComponent::text("[Confirm]")
                .color_named(NamedColor::Red)
                .click_event(ClickEvent::SuggestCommand { command: CONFIRM_COMMAND.into() }),
        )
        .add_child(TextComponent::text(format!(" or run {CONFIRM_COMMAND}")).color_named(NamedColor::Gold));
        context.source.send_feedback(message, false);
        Ok(1)
    }
}

struct Regenerate {
    host: Arc<Host>,
    target: SocketAddr,
    context: Arc<Context>,
}

impl CommandExecutor for Regenerate {
    fn execute(&self, context: &CommandContext) -> CommandExecutorResult {
        // Kick tunnel players while the old tunnel can still deliver the message,
        // so their clients show a disconnect instead of a frozen world.
        let reason = TextComponent::text(
            "This server's Tailcraft address changed. Ask the server admin for the new one.",
        );
        let mut kicked = 0;
        for player in context.source.server().get_all_players() {
            if is_tunnel_peer(player.client.address(), self.target) {
                player.kick(DisconnectReason::Kicked, &reason);
                kicked += 1;
            }
        }
        context.source.send_feedback(
            TextComponent::text(format!(
                "Disconnected {kicked} player(s) connected through Tailcraft. Making a new address; it will be printed in the console. Run /tailcraft address in a few seconds."
            )),
            true,
        );

        let host = Arc::clone(&self.host);
        let log = Arc::clone(&self.context);
        std::thread::spawn(move || {
            std::thread::sleep(KICK_FLUSH);
            if let Err(e) = host.regenerate() {
                log.log(format!("Could not make a new Tailcraft address: {e}"));
            }
        });
        Ok(kicked)
    }
}
