import { Segments } from "../../components/ui/segments.tsx";
import { Switch } from "../../components/ui/switch.tsx";
import { about, type Doing, type Plan } from "../../money.ts";
import { Field } from "../../parts/fields.tsx";
import { Cash } from "./parts.tsx";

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

export const TermForm = ({ plan, change }: { plan: Plan; change: (p: Partial<Plan>) => void }) => (
  <div>
    <Segments name="Term" value={plan.doing} options={doing} onChange={(doing) => change({ doing })} />
    <div className="my-3 grid grid-cols-2 gap-3">
      {plan.doing === "study" && (
        <>
          <Field label="Tuition">
            <Cash label="Tuition" cents={plan.tuition} onSave={(tuition) => change({ tuition })} />
          </Field>
          <Field label="OSAP">
            <Cash label="OSAP" cents={plan.osap} onSave={(osap) => change({ osap })} />
          </Field>
        </>
      )}
      {plan.doing === "work" && (
        <Field label="Pay after tax">
          <Cash label="Pay after tax" cents={plan.pay} onSave={(pay) => change({ pay })} />
        </Field>
      )}
      <Field label="Rent a month">
        <Cash label="Rent a month" cents={plan.rent} onSave={(rent) => change({ rent })} />
      </Field>
    </div>
    {plan.doing === "study" && (
      <>
        <Sure name="Tuition paid" on={plan.tuition_paid} turn={(tuition_paid) => change({ tuition_paid })} />
        <Sure name="OSAP confirmed" on={plan.osap_sure} turn={(osap_sure) => change({ osap_sure })} counted={plan.osap ? 0 : undefined} />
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
