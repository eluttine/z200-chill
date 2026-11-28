SYNMODE Base = MODULE SPEC
  GRANT Elem, Make;
  NEWMODE Elem = STRUCT(a INT);
  Make: PROC() RETURNS(INT) END Make;
END Base;
SYNMODE Base = MODULE BODY
  Make: PROC() RETURNS(INT);
    DCL temp Elem;
    temp.a := 7;
    RETURN temp.a;
  END Make;
END Base;
SYNMODE R = REGION SPEC BASED_ON Base
END R;
SYNMODE R = REGION BODY BASED_ON Base
END R;
M: MODULE
  SEIZE R;
  DCL r R;
  ASSERT r.Make() = 7;
  WRITELINE("inherited local mode ok");
END M;
