SYNMODE Base = MODULE SPEC
  GRANT Put, Get;
  NEWMODE Cell = STRUCT(n INT);
  DCL Ptr REF Cell INIT := NULL;
  Put: PROC(n INT) END Put;
  Get: PROC() RETURNS(INT) END Get;
END Base;

SYNMODE Base = MODULE BODY
  Put: PROC(n INT);
    Ptr := ALLOCATE(Cell, [n]);
  END Put;
  Get: PROC() RETURNS(INT);
    RETURN Ptr->.n;
  END Get;
END Base;

SYNMODE R = REGION SPEC BASED_ON Base
END R;
SYNMODE R = REGION BODY BASED_ON Base
END R;

M: MODULE
  SEIZE R;
  DCL r R;
  Producer: PROCESS();
    r.Put(7);
  END Producer;
  Consumer: PROCESS();
    ASSERT r.Get() = 7;
  END Consumer;
  START Producer();
  START Consumer();
  WRITELINE("region ref process ok");
END M;
