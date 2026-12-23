// Has Pi go back in its conversation to before a message of the person's, as its own /tree does: it takes
// that from an extension alone. Given to the Pi of a chat of Moonship's own as it starts, where a going
// back waits for what is said next.
export default (pi) => {
    pi.registerCommand("moonship-back", {
        description: "Goes back to before a message, for Moonship",
        handler: async (row, ctx) => {
            const message = ctx.sessionManager.getEntry(row);
            if (!message) throw new Error("it has no record of that message any more.");
            // Something may have been said from there already, and Moonship ended before it knew.
            const way = ctx.sessionManager.getBranch().map((entry) => entry.id);
            if (!way.includes(row) && (!message.parentId || way.includes(message.parentId))) return;
            const { cancelled } = await ctx.navigateTree(row, { summarize: false });
            if (cancelled) throw new Error("an extension of its own stopped it.");
        },
    });
};
