import { Segments } from "../../components/ui/segments.tsx";
import { Switch } from "../../components/ui/switch.tsx";
import { about, type Doing, type Plan } from "../../money.ts";
import { Field } from "../../parts/fields.tsx";
import { Cash, Day } from "./parts.tsx";

export const doing = [
  ["study", "Study"],
  ["work", "Work"],
  ["off", "Off"],
] as const satisfies readonly (readonly [Doing, string])[];

const Sure = ({ name, on, turn, counted }: { name: string; on: boolean; turn: (on: boolean) => void; counted?: number }) => (
  <label className="flex min-h-[41px] items-center gap-3 border-t phone:min-h-11 border-line">
    <span className="flex-1">{name}</span>
    {counted !== undefined && !on && <span className="text-[14px] font-semibold text-alert">{about(counted)} counted</span>}
    <Switch checked={on} onCheckedChange={turn} />
  </label>
);

type Props = {
  plan: Plan;
  change: (p: Partial<Plan>) => void;
  /** Whether its first payday can be typed here. */
  first?: boolean;
};
export const TermForm = ({ plan, change, first }: Props) => (
  <div>
    <Segments name="Term" value={plan.doing} options={doing} onChange={(doing) => change({ doing })} />
    <div className="my-3 grid grid-cols-2 gap-3">
      {plan.doing === "study" && (
        <>
          <Field label="Tuition">
            <Cash label="Tuition" cents={plan.tuition} onSave={(tuition) => change({ tuition })} />
          </Field>
          <Field label="Tuition due">
            <Day label="Tuition due" day={plan.tuition_due} save={(tuition_due) => change({ tuition_due })} />
          </Field>
          <Field label="OSAP grants">
            <Cash label="OSAP grants" cents={plan.grant} onSave={(grant) => change({ grant })} />
          </Field>
          <Field label="OSAP loans">
            <Cash label="OSAP loans" cents={plan.osap} onSave={(osap) => change({ osap })} />
          </Field>
        </>
      )}
      {plan.doing === "work" && (
        <>
          <Field label="Take-home each payday">
            <Cash label="Take-home each payday" cents={plan.pay} onSave={(pay) => change({ pay })} />
          </Field>
          {first && (
            <Field label="First payday">
              <Day label="First payday" day={plan.payday} save={(payday) => change({ payday })} />
            </Field>
          )}
        </>
      )}
      <Field label="Rent a month">
        <Cash label="Rent a month" cents={plan.rent} onSave={(rent) => change({ rent })} />
      </Field>
    </div>
    {plan.doing === "study" && (
      <>
        <Sure name="Tuition paid" on={plan.tuition_paid} turn={(tuition_paid) => change({ tuition_paid })} />
        <Sure
          name="OSAP confirmed"
          on={plan.osap_sure}
          turn={(osap_sure) => change({ osap_sure })}
          counted={plan.osap || plan.grant ? 0 : undefined}
        />
      </>
    )}
    {plan.doing === "work" && (
      <Sure name="Job confirmed" on={plan.pay_sure} turn={(pay_sure) => change({ pay_sure })} counted={plan.pay ? 0 : undefined} />
    )}
    <div className="flex min-h-[50px] items-center border-t border-line">
      <span className="flex-1">Rent paid by</span>
      <Segments
        name="Rent paid by"
        value={plan.rent_mine ? "me" : "parents"}
        options={[
          ["parents", "Parents"],
          ["me", "Me"],
        ]}
        onChange={(v) => change({ rent_mine: v === "me" })}
      />
    </div>
  </div>
);
