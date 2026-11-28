//! `/tailcraft address` and `/tailcraft regenerate`, for ops level 4 and the console.

use std::sync::Arc;

use pumpkin::command::CommandContext;
use pumpkin::command::argument_builder::{ArgumentBuilder, command, literal};
use pumpkin::command::node::{CommandExecutor, CommandExecutorResult};
use pumpkin::plugin::Context;
use pumpkin_util::PermissionLvl;
use pumpkin_util::permission::{Permission, PermissionDefault};
use pumpkin_util::text::TextComponent;
use pumpkin_util::text::click::ClickEvent;
use pumpkin_util::text::color::NamedColor;
use tailcraft_host::Host;

const DESCRIPTION: &str = "Show or regenerate the Tailcraft address";
/// Registered relative to the plugin; Pumpkin prefixes it with `tailcraft:`.
const PERMISSION: &str = "command.tailcraft";

pub fn register(context: &Context, host: Arc<Host>) -> Result<(), String> {
    context.register_permission(Permission::new(
        &format!("tailcraft:{PERMISSION}"),
        DESCRIPTION,
        PermissionDefault::Op(PermissionLvl::Four),
    ))?;
    context.register_command(
        command("tailcraft", DESCRIPTION)
            .then(literal("address").executes(Address(Arc::clone(&host))))
            .then(literal("regenerate").executes(Regenerate(host))),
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

struct Regenerate(Arc<Host>);

impl CommandExecutor for Regenerate {
    fn execute(&self, context: &CommandContext) -> CommandExecutorResult {
        match self.0.regenerate() {
            Ok(()) => context.source.send_feedback(
                TextComponent::text(
                    "Making a new Tailcraft address. The old address no longer works. The new one will be printed in the console; run /tailcraft address in a few seconds.",
                ),
                true,
            ),
            Err(e) => context
                .source
                .send_error(TextComponent::text(format!("Could not make a new Tailcraft address: {e}"))),
        }
        Ok(1)
    }
}
