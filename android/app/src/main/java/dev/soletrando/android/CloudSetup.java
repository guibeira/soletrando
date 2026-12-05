package dev.soletrando.android;

import android.os.Handler;
import android.os.Looper;

import java.io.IOException;
import java.util.List;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.function.Consumer;

/** Owns one selection flow. Nothing switches engines until the user accepts the ready state. */
final class CloudSetup {
    enum Step { REQUESTING_CODE, APPROVAL, CODE_EXPIRED, SIGN_IN_ERROR, LOADING_COMPUTERS, COMPUTERS,
        CHECKING, VOICE_MISSING, INSTALLING, INSTALL_FAILED, INSTALL_UNAVAILABLE, CONNECTION_FAILED, READY }

    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService network = Executors.newFixedThreadPool(2);
    private final CloudClient cloud = new CloudClient();
    private final CloudSessionStore sessions;
    private Runnable listener;
    private Future<?> task;
    private int generation;
    private CloudClient.Session session;

    Step step = Step.REQUESTING_CODE;
    CloudClient.DeviceCode deviceCode;
    CloudClient.ApprovalStatus approvalStatus = CloudClient.ApprovalStatus.WAITING;
    List<CloudClient.Team> teams = List.of();
    CloudClient.Team team;
    List<CloudClient.Computer> computers = List.of();
    CloudClient.Computer computer;
    EngineClient.Status status;
    String error = "";

    CloudSetup(CloudSessionStore sessions) { this.sessions = sessions; }

    void observe(Runnable listener) { this.listener = listener; }

    void open() {
        session = sessions.load();
        if (session == null) signIn();
        else loadTeams();
    }

    void signIn() {
        approvalStatus = CloudClient.ApprovalStatus.WAITING;
        final int attempt = begin(Step.REQUESTING_CODE);
        deviceCode = null;
        task = network.submit(() -> {
            try {
                CloudClient.DeviceCode code = cloud.startSignIn();
                post(attempt, () -> {
                    deviceCode = code;
                    step = Step.APPROVAL;
                    notifyChanged();
                });
                CloudClient.Session approved = cloud.awaitApproval(code, status -> post(attempt, () -> {
                    approvalStatus = status;
                    if (status == CloudClient.ApprovalStatus.RETRYING_CONNECTION) {
                        android.util.Log.i("SoletrandoCloud", "Connection interrupted during device approval. Retrying.");
                    }
                    notifyChanged();
                }));
                post(attempt, () -> {
                    try {
                        sessions.save(approved);
                        session = approved;
                        loadTeams();
                    } catch (Exception error) {
                        fail(Step.SIGN_IN_ERROR, "This phone could not store the iii Cloud sign-in.");
                    }
                });
            } catch (InterruptedException cancelled) {
                Thread.currentThread().interrupt();
            } catch (Exception error) {
                post(attempt, () -> fail(error instanceof CloudClient.Failure failure
                                && "DEVICE_CODE_EXPIRED".equals(failure.code) ? Step.CODE_EXPIRED : Step.SIGN_IN_ERROR,
                        message(error, "Could not sign in to iii Cloud. Try again.")));
            }
        });
    }

    private void loadTeams() {
        CloudClient.Session current = session;
        submit(Step.LOADING_COMPUTERS, Step.COMPUTERS, () -> cloud.teams(current), result -> {
            teams = result;
            if (teams.isEmpty()) {
                team = null;
                computers = List.of();
                step = Step.COMPUTERS;
                notifyChanged();
            } else {
                CloudClient.Team previous = team;
                selectTeam(teams.stream().filter(t -> previous != null && t.id().equals(previous.id()))
                        .findFirst().orElse(teams.get(0)));
            }
        });
    }

    void selectTeam(CloudClient.Team selected) {
        team = selected;
        computers = List.of();
        CloudClient.Session current = session;
        submit(Step.LOADING_COMPUTERS, Step.COMPUTERS, () -> cloud.computers(current, selected), result -> {
            computers = result;
            step = Step.COMPUTERS;
            notifyChanged();
        });
    }

    void retryComputers() {
        if (session == null || session.expired()) signIn();
        else if (team == null) loadTeams();
        else selectTeam(team);
    }

    void selectComputer(CloudClient.Computer selected) {
        if (!selected.selectable()) return;
        computer = selected;
        checkVoice();
    }

    void checkVoice() {
        if (computer == null) {
            backToComputers();
            return;
        }
        status = null;
        EngineClient.Endpoint endpoint = endpoint();
        submit(Step.CHECKING, Step.CONNECTION_FAILED, () -> EngineClient.inspectCloud(endpoint), result -> {
            status = result.voice();
            step = status != null ? Step.READY : result.canInstall() ? Step.VOICE_MISSING : Step.INSTALL_UNAVAILABLE;
            notifyChanged();
        });
    }

    void installVoice() {
        if (computer == null || step != Step.VOICE_MISSING && step != Step.INSTALL_FAILED) return;
        EngineClient.Endpoint endpoint = endpoint();
        submit(Step.INSTALLING, Step.INSTALL_FAILED, () -> EngineClient.installCloudVoice(endpoint), result -> {
            status = result;
            step = Step.READY;
            notifyChanged();
        });
    }

    EngineClient.Endpoint endpoint() { return EngineClient.Endpoint.cloud(computer, session); }

    void backToComputers() {
        cancel();
        computer = null;
        status = null;
        if (team == null || computers.isEmpty()) retryComputers();
        else {
            step = Step.COMPUTERS;
            notifyChanged();
        }
    }

    boolean back() {
        return switch (step) {
            case CHECKING, VOICE_MISSING, INSTALLING, INSTALL_FAILED, INSTALL_UNAVAILABLE, CONNECTION_FAILED, READY -> {
                backToComputers();
                yield true;
            }
            default -> false;
        };
    }

    private <T> void submit(Step loading, Step failed, Callable<T> work, Consumer<T> done) {
        int attempt = begin(loading);
        task = network.submit(() -> {
            try {
                T result = work.call();
                post(attempt, () -> done.accept(result));
            } catch (InterruptedException cancelled) {
                Thread.currentThread().interrupt();
            } catch (Exception error) {
                post(attempt, () -> {
                    if (error instanceof CloudClient.Failure failure && failure.signedOut()) {
                        sessions.clear();
                        session = null;
                        signIn();
                    } else {
                        fail(error instanceof EngineClient.InstallUnavailable ? Step.INSTALL_UNAVAILABLE : failed,
                                message(error, "Could not complete the request. Try again."));
                    }
                });
            }
        });
    }

    private int begin(Step loading) {
        cancel();
        step = loading;
        notifyChanged();
        return generation;
    }

    void cancel() {
        generation++;
        if (task != null) task.cancel(true);
        task = null;
        error = "";
    }

    void close() {
        cancel();
        network.shutdownNow();
    }

    private void post(int attempt, Runnable update) {
        main.post(() -> {
            if (attempt == generation) update.run();
        });
    }

    private void fail(Step next, String detail) {
        error = detail;
        step = next;
        notifyChanged();
    }

    private void notifyChanged() {
        if (listener != null) listener.run();
    }

    private static String message(Exception error, String fallback) {
        if (error instanceof CloudClient.Failure || error instanceof EngineClient.InstallUnavailable) {
            return error.getMessage();
        }
        // Do not expose HTTP requests or credentials in errors from transport or parsing libraries.
        if (error.getClass() == IOException.class && error.getMessage() != null && error.getMessage().length() < 160) {
            String message = error.getMessage();
            if (message.startsWith("Select a ready Whisper")
                    || message.startsWith("The computer did not finish") || message.startsWith("Installation is taking")
                    || message.startsWith("Could not confirm the installation")) return message;
        }
        return fallback;
    }
}
