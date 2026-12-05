package dev.soletrando.android;

import android.content.Context;
import android.annotation.SuppressLint;
import android.content.res.ColorStateList;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.InsetDrawable;
import android.graphics.drawable.RippleDrawable;
import android.graphics.drawable.StateListDrawable;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.View;
import android.util.TypedValue;
import android.widget.FrameLayout;
import android.widget.CompoundButton;
import android.widget.LinearLayout;
import android.widget.TextView;

final class Ui {
    static final int CANVAS = 0xff070707;
    static final int SURFACE = 0xff0e0e0e;
    static final int RAISED = 0xff161616;
    static final int FIELD = 0xff1b1b1b;
    static final int SELECTED = 0xff202020;
    static final int BORDER = 0xff2b2b2b;
    static final int TEXT = 0xfff5f5f5;
    static final int MUTED = 0xffb5b5b5;
    static final int SUBTLE = 0xff929292;
    static final int INK = 0xff0d0d0d;
    static final int GREEN = 0xff8bb89d;
    static final int RED = 0xffcf9290;
    static final int AMBER = 0xffc9ae7c;
    private static Typeface inter;

    static int dp(Context context, float value) {
        return Math.round(value * context.getResources().getDisplayMetrics().density);
    }

    static Typeface type(Context context, int weight) {
        if (inter == null) inter = Typeface.createFromAsset(context.getAssets(), "InterVariable.ttf");
        return Typeface.create(inter, weight, false);
    }

    static TextView text(Context context, String label, int size, int color, int weight) {
        TextView view = new TextView(context);
        view.setText(label);
        view.setTextColor(color);
        view.setTextSize(size);
        view.setTypeface(type(context, weight));
        view.setLineSpacing(dp(context, 2), 1f);
        return view;
    }

    static TextView designText(Context context, String label, int size, int color, int weight, float leading) {
        TextView view = text(context, label, size, color, weight);
        view.setLineHeight(Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP,
                size * leading, context.getResources().getDisplayMetrics())));
        return view;
    }

    static TextView caption(Context context, String label) {
        return designText(context, label, 10, MUTED, 600, 1.45f);
    }

    static TextView textAction(Context context, String label, Runnable run) {
        TextView view = action(context, label, false, run);
        buttonBackground(view, android.graphics.Color.TRANSPARENT, 8, 0);
        return view;
    }

    static GradientDrawable rounded(Context context, int color, int radius, int stroke) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(context, radius));
        if (stroke != 0) drawable.setStroke(dp(context, 1), stroke);
        return drawable;
    }

    static void buttonBackground(View view, int color, int radius, int stroke) {
        view.setBackground(new RippleDrawable(ColorStateList.valueOf(0x208bb89d),
                rounded(view.getContext(), color, radius, stroke), null));
    }

    static Mic floatingMic(Context context) {
        Mic mic = new Mic(context, INK, true);
        buttonBackground(mic, TEXT, 40, 0);
        return mic;
    }

    static TextView action(Context context, String label, boolean primary, Runnable run) {
        TextView view = text(context, label, 14, primary ? INK : TEXT, 500);
        view.setGravity(Gravity.CENTER);
        view.setMinHeight(dp(context, 48));
        view.setPadding(dp(context, 14), dp(context, 8), dp(context, 14), dp(context, 8));
        buttonBackground(view, primary ? TEXT : RAISED, 10, primary ? 0 : BORDER);
        view.setFocusable(true);
        view.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override public void onInitializeAccessibilityNodeInfo(View host,
                    android.view.accessibility.AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setClassName("android.widget.Button");
            }
        });
        view.setOnClickListener(clicked -> run.run());
        return view;
    }

    static LinearLayout column(Context context) {
        LinearLayout view = new LinearLayout(context);
        view.setOrientation(LinearLayout.VERTICAL);
        return view;
    }

    static LinearLayout row(Context context) {
        LinearLayout view = new LinearLayout(context);
        view.setGravity(Gravity.CENTER_VERTICAL);
        return view;
    }

    static LinearLayout card(Context context) {
        return card(context, SURFACE, 16);
    }

    static LinearLayout card(Context context, int color, int padding) {
        LinearLayout card = column(context);
        card.setBackground(rounded(context, color, 12, BORDER));
        int inset = dp(context, padding);
        card.setPadding(inset, inset, inset, inset);
        return card;
    }

    static void space(LinearLayout column, int height) {
        column.addView(new View(column.getContext()), 1, dp(column.getContext(), height));
    }

    static FrameLayout iconButton(Context context, Glyph.Kind icon, String label, Runnable run) {
        FrameLayout button = new FrameLayout(context);
        buttonBackground(button, RAISED, 24, 0);
        button.setContentDescription(label);
        button.setFocusable(true);
        button.setOnClickListener(view -> run.run());
        int size = dp(context, 22);
        Glyph glyph = new Glyph(context, icon, TEXT);
        button.addView(glyph, new FrameLayout.LayoutParams(size, size, Gravity.CENTER));
        return button;
    }

    static FrameLayout floatingMicTrash(Context context) {
        FrameLayout target = new FrameLayout(context);
        target.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        StateListDrawable background = new StateListDrawable();
        background.addState(new int[]{android.R.attr.state_activated}, rounded(context, FIELD, 32, RED));
        background.addState(new int[]{}, rounded(context, RAISED, 32, BORDER));
        target.setBackground(background);
        int size = dp(context, 24);
        target.addView(new Glyph(context, Glyph.Kind.TRASH, TEXT), new FrameLayout.LayoutParams(size, size, Gravity.CENTER));
        return target;
    }

    static FrameLayout navigationTab(Context context, String label, Glyph.Kind icon, boolean selected, Runnable run) {
        FrameLayout tab = new FrameLayout(context);
        tab.setContentDescription(label);
        tab.setSelected(selected);
        tab.setFocusable(true);
        tab.setOnClickListener(view -> run.run());
        tab.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override public void onInitializeAccessibilityNodeInfo(View host,
                    android.view.accessibility.AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setClassName("android.widget.Button");
            }
        });
        int inset = dp(context, 5);
        GradientDrawable pill = rounded(context, selected ? SELECTED : android.graphics.Color.TRANSPARENT, 19, 0);
        InsetDrawable background = new InsetDrawable(pill, 0, inset, 0, inset);
        InsetDrawable mask = new InsetDrawable(rounded(context, TEXT, 19, 0), 0, inset, 0, inset);
        tab.setBackground(new RippleDrawable(ColorStateList.valueOf(0x208bb89d), background, mask));

        LinearLayout content = row(context);
        content.setGravity(Gravity.CENTER);
        content.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        content.setPadding(dp(context, 4), 0, dp(context, 4), 0);
        int color = selected ? TEXT : MUTED;
        int size = dp(context, 18);
        View glyph = icon == null ? new Mic(context, color) : new Glyph(context, icon, color);
        content.addView(glyph, size, size);
        TextView title = text(context, label, 13, color, selected ? 600 : 500);
        title.setSingleLine();
        title.setEllipsize(TextUtils.TruncateAt.END);
        LinearLayout.LayoutParams name = new LinearLayout.LayoutParams(-2, -2);
        name.setMarginStart(dp(context, 7));
        content.addView(title, name);
        tab.addView(content, -1, -1);
        return tab;
    }

    static final class Toggle extends CompoundButton {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);

        Toggle(Context context) {
            super(context);
            setButtonDrawable(null);
            setBackground(null);
            setClickable(true);
            setFocusable(true);
        }

        @Override public CharSequence getAccessibilityClassName() { return "android.widget.Switch"; }

        @Override public void setChecked(boolean checked) {
            super.setChecked(checked);
            invalidate();
        }

        @Override protected void onDraw(Canvas canvas) {
            int width = dp(getContext(), 44);
            int height = dp(getContext(), 25);
            int pad = dp(getContext(), 4);
            float left = (getWidth() - width) / 2f;
            float top = (getHeight() - height) / 2f;
            paint.setColor(isChecked() ? TEXT : BORDER);
            canvas.drawRoundRect(left, top, left + width, top + height, height / 2f, height / 2f, paint);
            float radius = height / 2f - pad;
            paint.setColor(isChecked() ? SURFACE : MUTED);
            canvas.drawCircle(left + (isChecked() ? width - height / 2f : height / 2f), top + height / 2f, radius, paint);
        }
    }

    @SuppressLint("ViewConstructor") // Callers choose a design-system icon and its foreground color.
    static final class Glyph extends View {
        enum Kind { ENGINE, HISTORY, SETTINGS, GLOBE, CHEVRON, CHECK, PHONE, ARROW, SHARE, WIFI, STOP, TRASH,
            CLOUD, LOCK, MONITOR }
        private final Kind kind;
        private final int color;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path cloudOutline;

        Glyph(Context context, Kind kind, int color) {
            super(context);
            this.kind = kind;
            this.color = color;
            cloudOutline = kind == Kind.CLOUD ? cloudOutline() : null;
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        private static Path cloudOutline() {
            Path outline = new Path();
            outline.moveTo(6, 19);
            outline.cubicTo(0, 19, 0, 11, 6, 11);
            outline.cubicTo(6, 4, 16, 3, 18, 10);
            outline.cubicTo(24, 10, 24, 19, 18, 19);
            outline.close();
            return outline;
        }

        @Override protected void onDraw(Canvas canvas) {
            float size = Math.min(getWidth(), getHeight());
            canvas.save();
            canvas.translate((getWidth() - size) / 2, (getHeight() - size) / 2);
            canvas.scale(size / 24, size / 24);
            paint.setColor(color);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(1.8f);
            paint.setStrokeCap(Paint.Cap.ROUND);
            paint.setStrokeJoin(Paint.Join.ROUND);
            switch (kind) {
                case ENGINE -> {
                    canvas.drawRoundRect(3, 4, 21, 10, 1.4f, 1.4f, paint);
                    canvas.drawRoundRect(3, 14, 21, 20, 1.4f, 1.4f, paint);
                    canvas.drawLine(7, 7, 9, 7, paint);
                    canvas.drawLine(12, 7, 17, 7, paint);
                    canvas.drawLine(7, 17, 9, 17, paint);
                    canvas.drawLine(12, 17, 17, 17, paint);
                }
                case CLOUD -> canvas.drawPath(cloudOutline, paint);
                case LOCK -> {
                    canvas.drawRoundRect(5, 10, 19, 21, 2, 2, paint);
                    canvas.drawArc(8, 3, 16, 11, 180, 180, false, paint);
                    canvas.drawLine(8, 7, 8, 10, paint);
                    canvas.drawLine(16, 7, 16, 10, paint);
                    canvas.drawLine(12, 14, 12, 17, paint);
                }
                case MONITOR -> {
                    canvas.drawRoundRect(3, 4, 21, 16, 2, 2, paint);
                    canvas.drawLine(12, 16, 12, 20, paint);
                    canvas.drawLine(8, 20, 16, 20, paint);
                }
                case HISTORY -> {
                    canvas.drawCircle(12, 12, 9, paint);
                    canvas.drawLine(12, 7, 12, 12, paint);
                    canvas.drawLine(12, 12, 15, 14, paint);
                }
                case SETTINGS -> {
                    for (int row = 0; row < 3; row++) {
                        int y = 6 + row * 6;
                        canvas.drawLine(4, y, 20, y, paint);
                        canvas.drawCircle(row == 1 ? 16 : 9, y, 2.4f, paint);
                    }
                }
                case GLOBE -> {
                    canvas.drawCircle(12, 12, 10, paint);
                    canvas.drawOval(8, 2, 16, 22, paint);
                    canvas.drawLine(2, 12, 22, 12, paint);
                }
                case CHEVRON -> {
                    canvas.drawLine(9, 6, 15, 12, paint);
                    canvas.drawLine(15, 12, 9, 18, paint);
                }
                case CHECK -> {
                    canvas.drawLine(5, 12, 10, 17, paint);
                    canvas.drawLine(10, 17, 20, 7, paint);
                }
                case PHONE -> {
                    canvas.drawRoundRect(6, 2, 18, 22, 2, 2, paint);
                    canvas.drawLine(10, 18, 14, 18, paint);
                }
                case TRASH -> {
                    canvas.drawLine(4, 6, 20, 6, paint);
                    canvas.drawRect(9, 3, 15, 6, paint);
                    canvas.drawRoundRect(6, 6, 18, 21, 2, 2, paint);
                    canvas.drawLine(10, 10, 10, 17, paint);
                    canvas.drawLine(14, 10, 14, 17, paint);
                }
                case ARROW -> {
                    canvas.drawLine(4, 12, 20, 12, paint);
                    canvas.drawLine(14, 6, 20, 12, paint);
                    canvas.drawLine(20, 12, 14, 18, paint);
                }
                case SHARE -> {
                    canvas.drawLine(12, 3, 12, 16, paint);
                    canvas.drawLine(7, 8, 12, 3, paint);
                    canvas.drawLine(12, 3, 17, 8, paint);
                    canvas.drawLine(4, 13, 4, 21, paint);
                    canvas.drawLine(4, 21, 20, 21, paint);
                    canvas.drawLine(20, 21, 20, 13, paint);
                }
                case WIFI -> {
                    canvas.drawArc(-2, 5, 26, 33, 225, 90, false, paint);
                    canvas.drawArc(3, 10, 21, 28, 225, 90, false, paint);
                    canvas.drawArc(8, 15, 16, 23, 225, 90, false, paint);
                    canvas.drawPoint(12, 21, paint);
                }
                case STOP -> {
                    paint.setStyle(Paint.Style.FILL);
                    canvas.drawRoundRect(3, 3, 21, 21, 4, 4, paint);
                }
            }
            canvas.restore();
        }
    }

    static void add(LinearLayout column, View child, int gap) {
        LinearLayout.LayoutParams layout = new LinearLayout.LayoutParams(-1, -2);
        layout.topMargin = dp(column.getContext(), gap);
        column.addView(child, layout);
    }

    @SuppressLint("ViewConstructor") // Icons are created programmatically with their foreground color.
    static final class Mic extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final int color;
        private final boolean scalesWithButton;

        Mic(Context context, int color) {
            this(context, color, false);
        }

        private Mic(Context context, int color, boolean scalesWithButton) {
            super(context);
            this.color = color;
            this.scalesWithButton = scalesWithButton;
        }

        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            int bounds = Math.min(getWidth(), getHeight());
            float size = scalesWithButton ? bounds * 24f / 56 : bounds;
            canvas.save();
            canvas.translate((getWidth() - size) / 2, (getHeight() - size) / 2);
            canvas.scale(size / 24, size / 24);
            paint.setColor(color);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(1.8f);
            paint.setStrokeCap(Paint.Cap.ROUND);
            canvas.drawRoundRect(8.5f, 2, 15.5f, 15, 3.5f, 3.5f, paint);
            canvas.drawArc(4.5f, 3.5f, 19.5f, 18.5f, 0, 180, false, paint);
            canvas.drawLine(12, 18.5f, 12, 22, paint);
            canvas.drawLine(8.5f, 22, 15.5f, 22, paint);
            canvas.restore();
        }
    }

    static final class Wave extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path contour = new Path();
        private final float[] levels = new float[24];
        private final int color;
        private final boolean bars;

        Wave(Context context) {
            this(context, GREEN, false);
        }

        Wave(Context context, int color, boolean bars) {
            super(context);
            this.color = color;
            this.bars = bars;
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        void freeze() {
            for (int i = 0; i < levels.length; i++) levels[i] = .26f + .72f * Math.abs((float) Math.sin(i * 1.81));
            invalidate();
        }

        void update(float level) {
            System.arraycopy(levels, 1, levels, 0, levels.length - 1);
            levels[levels.length - 1] = level;
            invalidate();
        }

        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            float mid = getHeight() / 2f;
            float step = getWidth() / (levels.length - 1f);
            paint.setColor(color);
            if (bars) {
                float slot = getWidth() / levels.length;
                float halfWidth = slot * .28f;
                for (int i = 0; i < levels.length; i++) {
                    float x = slot * (i + .5f);
                    float h = Math.max(dp(getContext(), 3), halfHeight(i, mid));
                    canvas.drawRoundRect(x - halfWidth, mid - h, x + halfWidth, mid + h, halfWidth, halfWidth, paint);
                }
                return;
            }
            contour.reset();
            contour.moveTo(0, mid);
            float previous = mid;
            for (int i = 1; i < levels.length; i++) {
                float y = mid + (i % 2 == 0 ? -1 : 1) * halfHeight(i, mid);
                float control = (i - .5f) * step;
                contour.cubicTo(control, previous, control, y, i * step, y);
                previous = y;
            }
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(dp(getContext(), 2));
            canvas.drawPath(contour, paint);
        }

        private float halfHeight(int index, float mid) {
            float window = (float) Math.sin(Math.PI * index / (levels.length - 1));
            return Math.max(.5f, mid * levels[index] * window);
        }
    }
}
