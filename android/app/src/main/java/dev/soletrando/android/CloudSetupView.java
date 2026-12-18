package dev.soletrando.android;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;
import android.widget.Toast;

import static dev.soletrando.android.Ui.add;
import static dev.soletrando.android.Ui.dp;
import static dev.soletrando.android.Ui.Glyph.Kind.*;
import static dev.soletrando.android.Ui.space;

final class CloudSetupView {
    private final Activity activity;
    private final LinearLayout body;

    CloudSetupView(Activity activity, LinearLayout body) {
        this.activity = activity;
        this.body = body;
    }

    void choose(Runnable direct, Runnable scan, Runnable cloud, Runnable back) {
        heading("ENGINE SETUP", "Choose your engine", "Choose where Soletrando sends your audio for transcription.");
        add(body, row(ENGINE, "Address and port", "Connect to an engine on your own computer.",
                null, Ui.MUTED, 96, direct), 26);
        add(body, row(ENGINE, "Scan QR code", "Use the engine address shown on your desktop.",
                null, Ui.MUTED, 96, scan), 16);
        add(body, row(CLOUD, "iii Cloud", "Sign in and choose a cloud computer.",
                null, Ui.MUTED, 96, cloud), 16);
        stretch();
        add(body, notice(LOCK, "Where your audio goes", "Your recordings are processed on the engine you choose."), 0);
        if (back != null) add(body, Ui.textAction(activity, "Back", back), 12);
        space(body, 16);
    }

    void render(CloudSetup setup, Runnable exit, Runnable complete, String readyAction, String nextStep) {
        String name = setup.computer == null ? "this computer" : setup.computer.name();
        switch (setup.step) {
            case REQUESTING_CODE, APPROVAL -> {
                intro("Sign in to iii Cloud", "Approve this device in your browser, then return to Soletrando.");
                if (setup.step == CloudSetup.Step.APPROVAL && setup.deviceCode != null) {
                    LinearLayout card = Ui.card(activity, Ui.SURFACE, 16);
                    add(card, centered("DEVICE CODE", 11, Ui.MUTED, 600), 0);
                    TextView code = centered(setup.deviceCode.userCode(), 22, Ui.TEXT, 600);
                    code.setTextIsSelectable(true);
                    code.setLetterSpacing(.12f);
                    code.setMinHeight(dp(activity, 48));
                    code.setBackground(Ui.rounded(activity, Ui.RAISED, 8, 0));
                    add(card, code, 12);
                    add(card, centered("Enter this code if the browser asks.", 12, Ui.MUTED, 400), 12);
                    add(body, card, 30);
                    boolean reconnecting = setup.approvalStatus == CloudClient.ApprovalStatus.RETRYING_CONNECTION;
                    add(body, centered(reconnecting ? "Connection interrupted. Retrying…" : "Waiting for approval",
                            12, reconnecting ? Ui.AMBER : Ui.MUTED, 500), 16);
                    footer("Open browser", () -> openBrowser(setup.deviceCode.browserUrl(),
                            "Open cloud.iii.dev/device in a browser and enter the code."), "Back", exit);
                } else {
                    progress("Requesting a sign-in code…");
                    footer(null, null, "Back", exit);
                }
            }
            case CODE_EXPIRED, SIGN_IN_ERROR -> {
                boolean expired = setup.step == CloudSetup.Step.CODE_EXPIRED;
                intro(expired ? "Sign-in code expired" : "Could not sign in",
                        expired ? "Your account was not connected. Get a new code to try again." : setup.error);
                if (expired) add(body, notice(HISTORY, "The previous code no longer works",
                        "Open the browser again after you get a new code."), 28);
                footer(expired ? "Get a new code" : "Try again", setup::signIn, "Back", exit);
            }
            case LOADING_COMPUTERS, COMPUTERS -> computers(setup, exit);
            case CHECKING -> {
                intro("Checking Voice", "Soletrando is checking whether this computer can run dictation.");
                add(body, row(CLOUD, name, "Connecting to the engine", null, Ui.MUTED, 72, null), 30);
                progress("Checking Voice Worker…");
                add(body, line("No audio has been sent.", 12, Ui.MUTED, 400), 16);
                footer(null, null, "Cancel", setup::backToComputers);
            }
            case VOICE_MISSING -> {
                intro("Voice Worker\nnot installed", name + " is connected. Install Voice Worker there to continue.");
                connected(name);
                add(body, notice(CLOUD, "Install on " + name,
                        "Voice Worker is installed on the selected cloud computer, not on this phone."), 16);
                footer("Install Voice Worker", setup::installVoice, "Choose another computer", setup::backToComputers);
            }
            case INSTALLING -> {
                intro("Installing\nVoice Worker", "Soletrando is adding Voice Worker to " + name + ". Wait while it starts.");
                connected(name);
                progress("Installing on " + name + "…");
                add(body, line("No audio has been sent.", 12, Ui.MUTED, 400), 16);
                footer(null, null, "Back to computers", setup::backToComputers);
            }
            case INSTALL_FAILED -> {
                intro("Installation failed", "Soletrando couldn’t install Voice Worker on " + name + ".");
                add(body, notice(WIFI, "Try again or install it in iii Cloud",
                        setup.error + " If you install Voice Worker yourself, check again."), 28);
                stretch();
                add(body, Ui.action(activity, "Try again", true, setup::installVoice), 0);
                add(body, Ui.textAction(activity, "Check again", setup::checkVoice), 4);
                add(body, Ui.textAction(activity, "Choose another computer", setup::backToComputers), 4);
                space(body, 12);
            }
            case INSTALL_UNAVAILABLE -> {
                intro("Installation\nunavailable", "Soletrando can connect to " + name + ", but it can’t add Voice Worker there.");
                connected(name);
                add(body, notice(WIFI, "Ask a computer admin", "Ask someone who manages this computer to install or start Voice Worker, then check again."), 16);
                footer("Check again", setup::checkVoice, "Choose another computer", setup::backToComputers);
            }
            case CONNECTION_FAILED -> {
                intro("Could not verify Voice", setup.error);
                footer("Check again", setup::checkVoice, "Choose another computer", setup::backToComputers);
            }
            case READY -> {
                intro("Engine connected", nextStep);
                connected(name);
                add(body, row(CHECK, "Voice Worker", "Available on this computer", null, Ui.GREEN, 72, null), 12);
                footer(readyAction, complete, "Choose another computer", setup::backToComputers);
            }
        }
    }

    private void computers(CloudSetup setup, Runnable exit) {
        intro("Choose a computer", "Select a running computer that you can access.");
        if (setup.team != null) {
            add(body, row(null, "Team", setup.team.name(), null, Ui.MUTED, 54, setup.teams.size() <= 1 ? null : () -> {
                String[] names = setup.teams.stream().map(CloudClient.Team::name).toArray(String[]::new);
                new AlertDialog.Builder(activity).setTitle("Team")
                        .setItems(names, (dialog, index) -> setup.selectTeam(setup.teams.get(index))).show();
            }), 24);
        }
        if (setup.step == CloudSetup.Step.LOADING_COMPUTERS) {
            progress("Loading computers…");
        } else if (!setup.error.isEmpty()) {
            add(body, notice(WIFI, "Could not load computers", setup.error), 24);
        } else if (setup.computers.isEmpty()) {
            CloudClient.Team team = setup.team;
            boolean canLinkToCreate = team != null && team.hasDashboardPath();
            String url = team == null ? CloudClient.DASHBOARD : team.createComputerUrl();
            add(body, notice(CLOUD, "No computers found",
                    "Create a computer in iii Cloud. When it is running, return here and tap Refresh."), 24);
            add(body, Ui.action(activity, canLinkToCreate ? "Create a computer" : "Open iii Cloud",
                    true, () -> openBrowser(url, "Open cloud.iii.dev in a browser to manage computers.")), 20);
        } else {
            for (CloudClient.Computer computer : setup.computers) {
                boolean running = "running".equals(computer.state());
                boolean stopped = "stopped".equals(computer.state());
                String badge = !computer.canOpen() ? "No access" : running ? "Running" : stopped ? "Stopped" : "Not ready";
                String detail = !computer.canOpen() ? "Ask your team to share access"
                        : running ? "Choose to connect" : stopped ? "Start it in iii Cloud first" : "Check this computer in iii Cloud";
                add(body, row(MONITOR, computer.name(), detail, badge,
                        computer.selectable() ? Ui.GREEN : computer.canOpen() ? Ui.AMBER : Ui.MUTED,
                        72, computer.selectable() ? () -> setup.selectComputer(computer) : null), 12);
            }
            add(body, line("Only running computers you can open are selectable.", 13, Ui.MUTED, 400), 16);
        }
        if (setup.step == CloudSetup.Step.COMPUTERS) add(body, Ui.textAction(activity, "Refresh", setup::retryComputers), 12);
        footer(null, null, "Back", exit);
    }

    private void openBrowser(String url, String fallback) {
        try {
            activity.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
        } catch (ActivityNotFoundException unavailable) {
            Toast.makeText(activity, fallback, Toast.LENGTH_LONG).show();
        }
    }

    private void connected(String name) {
        add(body, row(CHECK, name, "Connected to the engine", null, Ui.GREEN, 72, null), 30);
    }

    private void intro(String title, String description) { heading("ENGINE SETUP  /  III CLOUD", title, description); }

    private void heading(String caption, String title, String description) {
        add(body, line(caption, 11, Ui.MUTED, 600), 28);
        add(body, line(title, 30, Ui.TEXT, 600), 12);
        add(body, line(description, 14, Ui.MUTED, 400), 12);
    }

    private void progress(String description) {
        add(body, row(null, description, null, null, Ui.MUTED, 64, null), 16);
        ProgressBar bar = new ProgressBar(activity, null, android.R.attr.progressBarStyleHorizontal);
        bar.setIndeterminate(true);
        bar.setIndeterminateTintList(android.content.res.ColorStateList.valueOf(Ui.GREEN));
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, dp(activity, 4));
        params.topMargin = dp(activity, 16);
        body.addView(bar, params);
    }

    private LinearLayout notice(Ui.Glyph.Kind symbol, String title, String detail) {
        return row(symbol, title, detail, null, Ui.MUTED, 86, null);
    }

    private LinearLayout row(Ui.Glyph.Kind symbol, String title, String detail, String badge, int color,
            int height, Runnable action) {
        LinearLayout row = Ui.row(activity);
        row.setMinimumHeight(dp(activity, height));
        row.setPadding(dp(activity, 16), dp(activity, 10), dp(activity, 16), dp(activity, 10));
        if (action == null) row.setBackground(Ui.rounded(activity, Ui.SURFACE, 12, Ui.BORDER));
        else Ui.buttonBackground(row, Ui.SURFACE, 12, Ui.BORDER);
        if (symbol != null) row.addView(new Ui.Glyph(activity, symbol, color), dp(activity, 23), dp(activity, 23));
        LinearLayout copy = Ui.column(activity);
        copy.setPadding(symbol == null ? 0 : dp(activity, 12), 0, dp(activity, 8), 0);
        add(copy, line(title, 15, Ui.TEXT, 600), 0);
        if (detail != null) add(copy, line(detail, 12, Ui.MUTED, 400), 4);
        row.addView(copy, new LinearLayout.LayoutParams(0, -2, 1));
        if (badge != null) {
            TextView pill = centered(badge, 11, color, 500);
            pill.setPadding(dp(activity, 8), dp(activity, 4), dp(activity, 8), dp(activity, 4));
            pill.setBackground(Ui.rounded(activity, Ui.SELECTED, 13, 0));
            row.addView(pill, -2, -2);
        }
        if (action != null) {
            row.addView(new Ui.Glyph(activity, CHEVRON, Ui.SUBTLE), dp(activity, 16), dp(activity, 16));
            row.setFocusable(true);
            row.setOnClickListener(view -> action.run());
        }
        return row;
    }

    private void footer(String primary, Runnable action, String secondary, Runnable back) {
        stretch();
        if (primary != null) add(body, Ui.action(activity, primary, true, action), 0);
        add(body, Ui.textAction(activity, secondary, back), primary == null ? 0 : 12);
        space(body, 12);
    }

    private void stretch() {
        View gap = new View(activity);
        gap.setMinimumHeight(dp(activity, 24));
        body.addView(gap, new LinearLayout.LayoutParams(1, dp(activity, 24), 1));
    }

    private TextView line(String text, int size, int color, int weight) {
        return Ui.designText(activity, text, size, color, weight, 1.35f);
    }

    private TextView centered(String text, int size, int color, int weight) {
        TextView label = line(text, size, color, weight);
        label.setGravity(Gravity.CENTER);
        return label;
    }
}
